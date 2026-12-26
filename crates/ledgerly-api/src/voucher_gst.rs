//! GST on a voucher at the API (Wave 3 card C2; spec invariant 9: "GST tax on a voucher is
//! recomputed by the engine from masters + rule pack").
//!
//! Three things live here.
//!
//! * [`Api::voucher_gst`] runs `ledgerly_gst::compute::compute_voucher_tax` on a draft voucher with
//!   the bundled slab pack and the time of supply of the draft.
//! * [`Api::invoice_gst`] turns that answer into what an item invoice posts: the accounting lines
//!   and the stored GST block. The item invoice screen asks for it, so the screen computes nothing.
//! * [`with_gst`] runs inside `PostVoucher` and `AlterVoucher`. For an invoice-mode voucher that
//!   posts to GST ledgers (a ledger with a CGST, SGST, UTGST, IGST or cess tax kind), it recomputes
//!   the tax and either fills `Voucher::gst` or refuses the voucher.
//!
//! # The rule at posting
//!
//! The model has no flagged override fields yet, so no hand-typed tax may differ from the engine
//! (invariant 9 allows overrides only on flagged fields). Per tax head the lines posted to that
//! head's ledgers must total the engine's figure, on the side the voucher kind requires: a sales
//! invoice or debit note credits tax, a purchase or credit note debits it. Otherwise the post is
//! refused with `EngineError::Invalid { field: "GST", .. }`, saying which head and both figures
//! (purchases and debit notes included: the hand-typed tax of a supplier's bill is checked too).
//!
//! * Computed and agreeing: `Voucher::gst` is filled with the engine's block (pack version,
//!   one line per head and rate, the engine's round-off).
//! * The engine does not compute the voucher (`Unsupported`, for example tax posted by a
//!   composition supplier, reverse charge or a missing place of supply): nothing can be compared, so the voucher is
//!   posted as typed with `gst` left empty. Changing this to a refusal is one line in [`with_gst`];
//!   it is not done because Wave 2 vouchers and tests post such vouchers today.
//! * A voucher with no GST ledger line, a plain Dr/Cr voucher, a company without the GST feature
//!   and a voucher kind that is not sales, purchase, credit note or debit note are not touched.
//!
//! # What an item invoice posts
//!
//! Party line for the invoice total, one line per sales or purchase ledger of the inventory lines,
//! and one line per stored tax line. The tax ledger of a head is the only ledger of that tax kind
//! (or, with rate-specific ledgers, the one whose rate equals the head's percent). Several
//! candidates, none, or a non-zero round-off (the model has no "invoice rounding" ledger type,
//! which TallyPrime uses; see
//! <https://help.tallysolutions.com/tally-prime/gst-master-setup/india-gst-expense-income-non-revenue-invoice-round-off-ledgers-tally/>,
//! read 2026-11-21) make the answer `Unsupported`, never a guess.

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{
    Date, Decimal, DrCr, Gstin, LedgerId, MoneyError, Outcome, Paise, Rate, SignedAmount,
    VoucherId, VoucherTypeId,
};
use ledgerly_engine::EngineError;
use ledgerly_gst::GstError;
use ledgerly_gst::compute::{
    GstBreakup, LineTax, NoTaxSupplier, compute_voucher_tax, no_tax_supplier, rounded_shares,
};
use ledgerly_gst::pack::{RulePack, load_pack};
use ledgerly_gst::rcm::RcmPayable;
use ledgerly_model::{
    BaseVoucherKind, BillAllocation, BillRefKind, Books, CostAllocation, ForexAmount, GstLine,
    LedgerLine, NumberingMethod, ReservedLedger, StoredGst, TaxLedgerKind, Voucher, VoucherMode,
};

use crate::error::ApiError;
use crate::facade::Api;
use crate::gst::BUNDLED_RATE_PACK;
use crate::tax_pick::{
    MissingTaxLedger, TaxLedgerCandidate, TaxLedgerPicks, TaxLedgerQuestion, missing_reason,
};

/// The accounting lines and the GST block of an item invoice, from the engine's tax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceGst {
    /// The engine's tax computation the rest is built from.
    pub breakup: GstBreakup,
    /// The invoice value: taxable value plus the tax heads plus the round-off to the whole rupee.
    pub invoice_total: Paise,
    /// The accounting lines: party, sales or purchase ledgers, tax ledgers. They balance.
    pub ledger_lines: Vec<LedgerLine>,
    /// The block to store on the voucher.
    pub stored: StoredGst,
    /// The tax box rows: each head at each rate, by rate then head, as "CGST 9% on 1,30,085.00".
    /// Empty when the rounded rows would not add up to the head totals (the box then lists the
    /// head totals alone, since showing rows that disagree with the posting would be a wrong
    /// number).
    pub rate_rows: Vec<RateRow>,
    /// The input credit of a purchase draft; `None` for any other kind of voucher (never zero).
    pub eligible_itc: Option<Outcome<EligibleItc>>,
    /// The tax the company owes on a purchase marked reverse charge, which the supplier does not
    /// charge and the purchase does not post; `None` on any other voucher.
    pub reverse_charge: Option<RcmPayable>,
    /// Why a purchase or debit note carries no tax: its supplier is a composition or an
    /// unregistered one and charges none (round s75); `None` on any other voucher.
    pub no_tax: Option<NoTaxSupplier>,
    /// The amounts in a foreign currency of [`InvoiceGst::ledger_lines`] (the party line, its
    /// bill and the sales or purchase ledgers) when the stock lines are priced in one; empty
    /// otherwise. The voucher keeps its stock lines' own amounts beside these.
    pub forex: Vec<ledgerly_model::LineForex>,
}

/// The input tax credit of a purchase draft, by the rule GSTR-3B 4(A) uses. It cannot know the
/// s.16(2) conditions (the supplier's bill in 2B, receipt, payment within 180 days), so it is the
/// credit that is eligible before those are met.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EligibleItc {
    /// Tax on lines whose credit the rule allows: each head summed unrounded over those lines,
    /// rounded once to the paisa, then added.
    pub eligible: Paise,
    /// Tax on lines whose credit is ineligible or blocked.
    pub not_claimable: Paise,
}

/// One row of the tax box: a tax head at one rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateRow {
    /// `CGST`, `SGST`, `UTGST` or `IGST`.
    pub head: String,
    /// The head's own rate in percent (half the slab for CGST, SGST and UTGST).
    pub rate_percent: Decimal,
    /// The taxable value of the lines at this rate.
    pub taxable: Paise,
    /// The head's tax on them, rounded to the paisa from the unrounded line tax.
    pub amount: Paise,
}

/// One bill reference the user typed for the party line of an invoice (TallyPrime's Bill-wise
/// Details screen, <https://help.tallysolutions.com/advances-received/>, read 2026-11-25).
///
/// A bill-wise party with no references gets one [`BillRefKind::New`] for the whole invoice value.
/// References split the value: those with an amount take it, and at most one without an amount
/// takes what is left. They must add up to the invoice value exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyBill {
    /// New Ref, Agst Ref, Advance or On Account.
    pub kind: BillRefKind,
    /// The bill's name. Empty on a New Ref means the voucher number: the engine names it when the
    /// voucher is posted and has its number. Ignored on On Account.
    pub name: String,
    /// The part of the invoice value on this reference; `None` takes the remainder.
    pub amount: Option<Paise>,
    /// Credit days from the voucher date; the party master's default when `None` on a New Ref.
    pub credit_days: Option<u32>,
    /// Due date, instead of credit days.
    pub due_date: Option<Date>,
    /// On an invoice priced in a foreign currency, the bill's amount in that currency with its
    /// rate of exchange (round s26); `amount` is then its value in rupees. `None` for a bill in
    /// rupees, or one that takes the remainder.
    pub forex: Option<ForexAmount>,
}

/// A tax ledger of the masters or of a voucher.
pub(crate) struct TaxLedger {
    pub(crate) id: LedgerId,
    pub(crate) kind: TaxLedgerKind,
    pub(crate) rate: Option<Rate>,
}

impl Api {
    /// Runs the GST engine on a draft voucher with the bundled slab pack, selected by the
    /// voucher's time of supply (its supply date, else its date).
    ///
    /// The draft needs no number or id. `Unsupported` carries the engine's reason (for example no
    /// place of supply, a composition supplier, or a rate with no verified slab).
    ///
    /// # Errors
    /// [`ApiError::Gst`] when a master the voucher names is missing, the pack is malformed or
    /// arithmetic overflows; [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn voucher_gst(&self, v: &Voucher) -> Result<Outcome<GstBreakup>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let pack = entry_pack(books, v)?;
        if v.mode == VoucherMode::AsVoucher {
            return Ok(crate::as_voucher::breakup(books, v, &pack)?);
        }
        Ok(compute_for(books, v, &pack)?)
    }

    /// The accounting lines and stored GST block of an item invoice (a draft with inventory lines
    /// and no ledger lines), built from [`Api::voucher_gst`].
    ///
    /// # Errors
    /// As [`Api::voucher_gst`].
    pub fn invoice_gst(&self, v: &Voucher) -> Result<Outcome<InvoiceGst>, ApiError> {
        self.invoice_gst_with_bills(v, &[])
    }

    /// [`Api::invoice_gst`] with the bill references typed for the party line. See [`PartyBill`]:
    /// no references on a bill-wise party means one New Ref for the invoice value; references on a
    /// party that is not bill-wise, or ones that do not add up to the value, are `Unsupported`.
    ///
    /// # Errors
    /// As [`Api::voucher_gst`].
    pub fn invoice_gst_with_bills(
        &self,
        v: &Voucher,
        bills: &[PartyBill],
    ) -> Result<Outcome<InvoiceGst>, ApiError> {
        self.invoice_gst_picked(v, bills, &TaxLedgerPicks::default())
    }

    /// [`Api::invoice_gst_with_bills`] with the tax ledger of each head given (round s77). A head
    /// with no pick takes the only ledger that fits, as before; a pick must be a ledger of the
    /// head's kind and, when fixed to a rate, of the rate of the head, or the answer is
    /// `Unsupported` with the reason. The tax of each head is the engine's, whatever the ledger.
    /// An entry made as ledger lines names its tax ledgers in its lines and ignores `picks`.
    ///
    /// # Errors
    /// As [`Api::voucher_gst`].
    pub fn invoice_gst_picked(
        &self,
        v: &Voucher,
        bills: &[PartyBill],
        picks: &TaxLedgerPicks,
    ) -> Result<Outcome<InvoiceGst>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let pack = entry_pack(books, v)?;
        if v.mode == VoucherMode::AsVoucher {
            return Ok(crate::as_voucher::invoice(books, v, &pack, bills)?);
        }
        match v.mode {
            VoucherMode::ItemInvoice if v.ledger_lines.iter().all(is_itc_mark_only) => {}
            VoucherMode::AccountingInvoice if v.inventory_lines.is_empty() => {}
            VoucherMode::ItemInvoice | VoucherMode::AccountingInvoice | VoucherMode::AsVoucher => {
                return Ok(Outcome::unsupported(
                    "accounting lines for this voucher",
                    "only an item invoice without ledger lines (or with lines that only carry the input credit mark of a purchase ledger), or an accounting invoice with only its particulars, gets its lines from the tax engine",
                ));
            }
        }
        if v.reverse_charge {
            return reverse_charge_invoice(books, v, bills);
        }
        let breakup = match compute_for(books, v, &pack)? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let built =
            build_invoice_picked(books, v, breakup, bills, (&all_tax_ledgers(books), picks))?;
        match built {
            Outcome::Value(gst) => Ok(Outcome::Value(
                self.credit_after_restoration(books, v, gst)?,
            )),
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// The heads and rates of the draft `v` that several tax ledgers fit, one question each (rates
    /// of a head with the same candidates share one), so a screen can ask which (round s77). Each
    /// carries the ledger `picks` gives when it is a candidate; the picks of the answered questions
    /// are [`TaxLedgerPicks::from_questions`]. Empty when every head and rate has one ledger, for
    /// an entry made as ledger lines (which names its ledgers itself) and for a purchase under
    /// reverse charge (which posts no tax).
    ///
    /// `Unsupported` when the engine cannot work the draft out (the same answer as
    /// [`Api::voucher_gst`]).
    ///
    /// # Errors
    /// As [`Api::voucher_gst`].
    pub fn tax_ledger_questions(
        &self,
        v: &Voucher,
        picks: &TaxLedgerPicks,
    ) -> Result<Outcome<Vec<TaxLedgerQuestion>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if v.mode == VoucherMode::AsVoucher || v.reverse_charge {
            return Ok(Outcome::Value(Vec::new()));
        }
        let pack = entry_pack(books, v)?;
        let breakup = match compute_for(books, v, &pack)? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let asked = tax_questions(books, &breakup, &all_tax_ledgers(books), picks)
            .map_err(GstError::from)?;
        Ok(Outcome::Value(asked))
    }

    /// The tax heads of the draft `v` that no ledger can take, in the order CGST, SGST, UTGST,
    /// IGST (round s110): the user makes the tax ledgers, so a new company has none, and
    /// [`Api::invoice_gst`] is `Unsupported` until each head has one. Empty in the cases
    /// [`Api::tax_ledger_questions`] is empty for because no tax is posted.
    ///
    /// `Unsupported` when the engine cannot work the draft out (the same answer as
    /// [`Api::voucher_gst`]).
    ///
    /// # Errors
    /// As [`Api::voucher_gst`].
    pub fn missing_tax_ledgers(
        &self,
        v: &Voucher,
    ) -> Result<Outcome<Vec<MissingTaxLedger>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if v.mode == VoucherMode::AsVoucher || v.reverse_charge {
            return Ok(Outcome::Value(Vec::new()));
        }
        let pack = entry_pack(books, v)?;
        let breakup = match compute_for(books, v, &pack)? {
            Outcome::Value(b) => b,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let missing =
            missing_heads(books, &breakup, &all_tax_ledgers(books)).map_err(GstError::from)?;
        Ok(Outcome::Value(missing))
    }

    /// The bills of `ledger` still open on `as_of` (the list of the payment and receipt screens'
    /// bill-wise details). A ledger that does not track bills has none.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the ledger does not exist or its bills cannot be worked out (for
    /// example a bill-wise ledger with an opening balance, which has no bill breakup);
    /// [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn open_bills(
        &self,
        ledger: LedgerId,
        as_of: Date,
    ) -> Result<Outcome<Vec<ledgerly_engine::bills::OpenBill>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(Outcome::Value(ledgerly_engine::bills::open_bills(
            books, ledger, as_of,
        )?))
    }

    /// As [`Api::open_bills`], with the allocations of `voucher` left out: the list for the
    /// bill-wise details of an alteration of that voucher, where a bill it settled shows what it
    /// settled open again (round s32).
    ///
    /// # Errors
    /// As [`Api::open_bills`].
    pub fn open_bills_without(
        &self,
        ledger: LedgerId,
        as_of: Date,
        voucher: VoucherId,
    ) -> Result<Outcome<Vec<ledgerly_engine::bills::OpenBill>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(Outcome::Value(ledgerly_engine::bills::open_bills_without(
            books, ledger, as_of, voucher,
        )?))
    }

    /// The number the engine will give the next voucher of type `type_id` dated `date`, for the
    /// title of a new voucher ("Sales invoice SI/0418"). `None` when the type takes a number typed
    /// in or has no numbers. `Unsupported` when the type has several series (the screen has no
    /// series choice yet).
    ///
    /// The number is a preview: it is allocated when the voucher is posted.
    ///
    /// # Errors
    /// [`ApiError::Engine`] when the type is unknown or numbering cannot continue;
    /// [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn next_voucher_number(
        &self,
        type_id: VoucherTypeId,
        date: Date,
    ) -> Result<Outcome<Option<String>>, ApiError> {
        self.next_voucher_number_of(type_id, date, None)
    }

    /// [`Api::next_voucher_number`] for a voucher of the registration `gstin`, in a company with
    /// several GSTINs: each has its own sequence of invoices, notes and challans (round s110).
    ///
    /// # Errors
    /// As [`Api::next_voucher_number`].
    pub fn next_voucher_number_of(
        &self,
        type_id: VoucherTypeId,
        date: Date,
        gstin: Option<&Gstin>,
    ) -> Result<Outcome<Option<String>>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let vt =
            books
                .masters
                .voucher_types
                .get(&type_id)
                .ok_or_else(|| EngineError::NotFound {
                    what: format!("voucher type {}", type_id.0),
                })?;
        match vt.numbering.method {
            NumberingMethod::Manual | NumberingMethod::None => return Ok(Outcome::Value(None)),
            // Manual Override prefills this number; Multi-User Auto shows it as `N<Auto>`.
            NumberingMethod::Automatic
            | NumberingMethod::AutomaticManualOverride
            | NumberingMethod::MultiUserAuto => {}
        }
        if !vt.numbering.series.is_empty() {
            return Ok(Outcome::unsupported(
                "next number of a voucher type with several series",
                "choose the series first; the screen has no series choice yet",
            ));
        }
        let number = ledgerly_engine::numbering::next_number_of(
            vt,
            None,
            gstin,
            date,
            books,
            Some(self.numbers()),
        )?;
        Ok(Outcome::Value(Some(number)))
    }
}

/// The rules an entry is worked out with: the rate slabs, whose version the stored block records.
/// A purchase from a supplier that charges no tax also needs the reverse-charge class list, to
/// tell whether the company owes the tax itself (round s75).
fn entry_pack(books: &Books, v: &Voucher) -> Result<RulePack, ApiError> {
    if no_tax_supplier(v, &books.masters)?.is_some() {
        crate::gst::bundled_pack()
    } else {
        Ok(load_pack(BUNDLED_RATE_PACK)?)
    }
}

/// The invoice's date for a note on a customer's invoice that gives the invoice's number only.
fn undated_original(books: &Books, v: &Voucher) -> Option<Date> {
    let base = books.masters.voucher_types.get(&v.type_id)?.base;
    let outward = base == BaseVoucherKind::CreditNote || v.rare.customer_debit_note;
    if !outward || v.reference_date.is_some() || v.rare.supply_date.is_some() {
        return None;
    }
    ledgerly_gst::gstr1::note_original_date(books, v)
}

/// Runs the engine for `v` on the rule set of the day whose rates it takes
/// (`Masters::rate_day`). A note that names its invoice without the date is `Unsupported` when the
/// tax on the invoice's day is another: which of the two is meant is then the user's to say.
pub(crate) fn compute_for(
    books: &Books,
    v: &Voucher,
    pack: &RulePack,
) -> Result<Outcome<GstBreakup>, GstError> {
    let breakup = compute_dated(books, v, pack)?;
    if let Some(day) = undated_original(books, v)
        && let Outcome::Value(own) = &breakup
    {
        let dated = Voucher {
            reference_date: Some(day),
            ..v.clone()
        };
        let same = match compute_dated(books, &dated, pack)? {
            Outcome::Value(b) => b.totals == own.totals && b.heads == own.heads,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if !same {
            return Ok(Outcome::unsupported(
                "GST on this note",
                format!(
                    "the tax on its lines was another on {day}, the date of the invoice it \
                     names, and a note carries the tax of its invoice (CGST Act s.34); enter that \
                     date as the reference date"
                ),
            ));
        }
    }
    Ok(breakup)
}

fn compute_dated(
    books: &Books,
    v: &Voucher,
    pack: &RulePack,
) -> Result<Outcome<GstBreakup>, GstError> {
    if let Some(reason) = ledgerly_gst::registration_type::note_across_change(books, v) {
        return Ok(Outcome::unsupported("GST on this note", reason));
    }
    let tos = books.masters.rate_day(v);
    let rules = match pack.for_time_of_supply(tos) {
        Outcome::Value(rules) => rules,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let breakup = match compute_voucher_tax(v, &books.masters, &rules, &books.company)? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    // A sale (or a note on one) whose tax the e-commerce operator pays under s.9(5) charges none
    // (round s99): the tax worked out is for GSTR-1 Table 14(b), not for the voucher.
    Ok(Outcome::Value(ledgerly_gst::posted_tax::charged_breakup(
        books, v, &breakup,
    )?))
}

/// Runs the engine for delivery note `v` as a supply by the company, on the rule set of its time
/// of supply (round s88: the e-way bill of a delivery note).
pub(crate) fn compute_note_for(
    books: &Books,
    v: &Voucher,
    pack: &RulePack,
) -> Result<Outcome<GstBreakup>, GstError> {
    let tos = v.rare.supply_date.unwrap_or(v.date);
    let rules = match pack.for_time_of_supply(tos) {
        Outcome::Value(rules) => rules,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    ledgerly_gst::compute::compute_delivery_note_tax(v, &books.masters, &rules, &books.company)
}

/// The side the tax lines of a voucher kind are posted on, or `None` for a kind that is not taxed.
pub(crate) fn tax_side(base: BaseVoucherKind) -> Option<DrCr> {
    ledgerly_gst::posted_tax::tax_side(base)
}

/// `true` for the tax kinds the GST engine computes.
pub(crate) fn is_gst_head(kind: TaxLedgerKind) -> bool {
    match kind {
        TaxLedgerKind::Cgst
        | TaxLedgerKind::Sgst
        | TaxLedgerKind::Utgst
        | TaxLedgerKind::Igst
        | TaxLedgerKind::Cess => true,
        TaxLedgerKind::Tds | TaxLedgerKind::Tcs | TaxLedgerKind::Other => false,
    }
}

fn head_label(kind: TaxLedgerKind) -> &'static str {
    match kind {
        TaxLedgerKind::Cgst => "CGST",
        TaxLedgerKind::Sgst => "SGST",
        TaxLedgerKind::Utgst => "UTGST",
        TaxLedgerKind::Igst => "IGST",
        TaxLedgerKind::Cess => "cess",
        TaxLedgerKind::Tds => "TDS",
        TaxLedgerKind::Tcs => "TCS",
        TaxLedgerKind::Other => "other duty",
    }
}

fn refused(reason: String) -> EngineError {
    EngineError::Invalid {
        field: "GST".to_owned(),
        reason,
    }
}

/// The ledger lines of `v` that post to a GST tax ledger, with the ledger.
pub(crate) fn typed_tax_lines<'v>(
    v: &'v Voucher,
    books: &Books,
) -> Vec<(&'v LedgerLine, TaxLedger)> {
    v.ledger_lines
        .iter()
        .filter_map(|line| {
            let tax = books.masters.ledgers.get(&line.ledger)?.tax?;
            is_gst_head(tax.kind).then_some((
                line,
                TaxLedger {
                    id: line.ledger,
                    kind: tax.kind,
                    rate: tax.rate_percent,
                },
            ))
        })
        .collect()
}

/// Recomputes the GST of an invoice-mode voucher at `PostVoucher` and `AlterVoucher`.
///
/// See the module docs for the rule. Returns the voucher with `gst` filled (or emptied when the
/// engine cannot compute it), or refuses it.
///
/// # Errors
/// [`EngineError::Invalid`] on field `GST` when a hand-typed tax line disagrees with the engine
/// (the reason names the head and both amounts), or when the engine fails on the masters.
pub(crate) fn with_gst(v: Voucher, books: &Books) -> Result<Voucher, EngineError> {
    // A missing voucher type is reported by the engine's own voucher checks.
    if let Ok(Some(reason)) = crate::registration::entry_refusal(&v, books) {
        return Err(refused(reason));
    }
    check_gst(v, books, false).map(|(v, _)| v)
}

/// [`with_gst`] for a voucher read from the other program's XML file (round s78): the voucher is
/// posted as the file has it. Where the engine's tax agrees the GST block is stored as for any
/// voucher; where it differs, or the engine fails on the masters, the voucher is returned with
/// `gst` empty and the second value says which head differs and both amounts.
///
/// # Errors
/// [`EngineError::Invalid`] only for a failure that is not about the tax figures (a rule pack that
/// cannot be read).
pub(crate) fn with_gst_imported(
    v: Voucher,
    books: &Books,
) -> Result<(Voucher, Option<String>), EngineError> {
    check_gst(v, books, true)
}

/// Whether `v` is the voucher saved under its id, with no stored GST block, changed in nothing
/// the GST depends on (date, supply date, reference date, party, place of supply, stock lines, ledger lines): a
/// narration or reference altered on a voucher the check could not store a block for (an imported
/// one) is kept as it is (round s78). Any change to those goes through the normal check.
pub(crate) fn unchanged_without_block(v: &Voucher, books: &Books) -> bool {
    let Some(saved) = books.vouchers.get(&v.id) else {
        return false;
    };
    saved.gst.is_none()
        && v.gst.is_none()
        && saved.date == v.date
        && saved.rare.supply_date == v.rare.supply_date
        && saved.reference_date == v.reference_date
        && saved.party == v.party
        && saved.rare.gst_registration == v.rare.gst_registration
        && saved.place_of_supply == v.place_of_supply
        && saved.inventory_lines == v.inventory_lines
        && saved.ledger_lines == v.ledger_lines
}

fn check_gst(
    mut v: Voucher,
    books: &Books,
    lenient: bool,
) -> Result<(Voucher, Option<String>), EngineError> {
    if !books.company.features.gst {
        return Ok((v, None));
    }
    match v.mode {
        VoucherMode::AccountingInvoice | VoucherMode::ItemInvoice => {}
        VoucherMode::AsVoucher => return Ok((v, None)),
    }
    let Some(side) = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .and_then(|t| tax_side(t.base))
    else {
        return Ok((v, None));
    };
    // A voucher that posts no tax carries none: a block with tax the caller sent along (the one
    // of lines since taken off) would be reported though the books do not hold it. The block of an
    // invoice that charges none (an export under bond) has no lines and stays.
    if v.gst.as_ref().is_some_and(|g| !g.lines.is_empty()) && typed_tax_lines(&v, books).is_empty()
    {
        v.gst = None;
    }
    let typed = typed_tax_lines(&v, books);
    // An imported voucher that posts no tax is still compared, so that the import report names a
    // taxable one (round s79).
    if typed.is_empty() && !lenient {
        return Ok((v, None));
    }
    let pack = load_pack(BUNDLED_RATE_PACK).map_err(|e| refused(e.to_string()))?;
    let breakup = match compute_for(books, &v, &pack) {
        Ok(Outcome::Value(b)) => b,
        Ok(Outcome::Unsupported(_)) => {
            v.gst = None;
            return Ok((v, None));
        }
        // A missing master is reported by the engine's own voucher checks.
        Err(GstError::NotFound { .. }) => return Ok((v, None)),
        Err(e) if lenient => {
            v.gst = None;
            let why = format!(
                "the GST engine could not work out the tax ({e}); posted as the file has it, with no GST block"
            );
            return Ok((v, Some(why)));
        }
        Err(e) => return Err(refused(e.to_string())),
    };
    if let Err(e) = check_typed_lines(&typed, side, &breakup) {
        if !lenient {
            return Err(e);
        }
        v.gst = None;
        let why =
            match ledgerly_gst::posted_tax::posted_tax_difference(&v, &books.masters, &breakup) {
                Ok(Some(d)) => format!(
                    "{}; posted as the file has it, with no GST block",
                    d.describe().replace("the voucher posts", "the file posts")
                ),
                Ok(None) | Err(_) => format!("{e}; posted as the file has it, with no GST block"),
            };
        return Ok((v, Some(why)));
    }
    if typed.is_empty() {
        return Ok((v, None));
    }
    let ledgers: Vec<TaxLedger> = typed.into_iter().map(|(_, ledger)| ledger).collect();
    v.gst = (stored_gst(&breakup, &ledgers)?).map(Box::new);
    Ok((v, None))
}

/// Refuses the voucher when its tax lines differ from the engine's totals per head.
fn check_typed_lines(
    typed: &[(&LedgerLine, TaxLedger)],
    side: DrCr,
    breakup: &GstBreakup,
) -> Result<(), EngineError> {
    let totals = &breakup.totals;
    let heads = [
        (TaxLedgerKind::Cgst, totals.cgst),
        (TaxLedgerKind::Sgst, totals.sgst),
        (TaxLedgerKind::Utgst, totals.utgst),
        (TaxLedgerKind::Igst, totals.igst),
        (TaxLedgerKind::Cess, totals.cess),
    ];
    for (kind, want) in heads {
        let mut on_side = Paise::ZERO;
        let mut other_side = Paise::ZERO;
        for (line, _) in typed.iter().filter(|(_, l)| l.kind == kind) {
            if line.amount.side == side {
                on_side = on_side.checked_add(line.amount.amount)?;
            } else {
                other_side = other_side.checked_add(line.amount.amount)?;
            }
        }
        if !other_side.is_zero() {
            return Err(refused(format!(
                "{} is posted on the wrong side: this kind of voucher posts it on the {side:?} side, and the lines on the other side total Rs {}",
                head_label(kind),
                other_side.to_rupees()
            )));
        }
        if on_side != want {
            return Err(refused(format!(
                "{} lines total Rs {} but the GST engine computes Rs {} from the masters and rule pack {} ({:?}); remove the hand-typed tax lines or correct them",
                head_label(kind),
                on_side.to_rupees(),
                want.to_rupees(),
                breakup.pack_version,
                breakup.heads,
            )));
        }
    }
    Ok(())
}

/// The ledgers of `ledgers` that take a head of `percent`: those fixed to exactly that rate, or
/// when there are none, those with no rate. In the order of their ids.
pub(crate) fn candidate_pool(
    ledgers: &[TaxLedger],
    kind: TaxLedgerKind,
    percent: Decimal,
) -> Vec<LedgerId> {
    let of_kind = || ledgers.iter().filter(|l| l.kind == kind);
    let exact: BTreeSet<LedgerId> = of_kind()
        .filter(|l| l.rate.is_some_and(|r| r.0 == percent))
        .map(|l| l.id)
        .collect();
    let pool: BTreeSet<LedgerId> = if exact.is_empty() {
        of_kind()
            .filter(|l| l.rate.is_none())
            .map(|l| l.id)
            .collect()
    } else {
        exact
    };
    pool.into_iter().collect()
}

/// The one ledger of `ledgers` that takes a head of `percent`, if there is exactly one.
fn pick_ledger(ledgers: &[TaxLedger], kind: TaxLedgerKind, percent: Decimal) -> Option<LedgerId> {
    match candidate_pool(ledgers, kind, percent).as_slice() {
        [only] => Some(*only),
        [] | [_, _, ..] => None,
    }
}

/// Why a ledger given for a head cannot take it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PickFault {
    /// It is not a tax ledger of the head's kind.
    NotOfKind,
    /// It is fixed to another rate than the head's.
    OtherRate(Rate),
}

/// A ledger given for a head that cannot take it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BadPick {
    pub(crate) ledger: LedgerId,
    pub(crate) kind: TaxLedgerKind,
    pub(crate) percent: Decimal,
    pub(crate) fault: PickFault,
}

/// What choosing the ledgers of an invoice's heads came to.
pub(crate) enum StoredOutcome {
    /// Every head has its ledger.
    Stored(StoredGst),
    /// A head has no single ledger, or the rows do not add up to the head totals.
    NoChoice,
    /// A ledger given for a head cannot take it.
    Refused(BadPick),
}

/// The ledger of a head of `percent`: the one given when it fits, else the only candidate.
/// `Err` when the one given does not fit; `Ok(None)` when none or several candidates remain.
fn chosen_ledger(
    ledgers: &[TaxLedger],
    kind: TaxLedgerKind,
    percent: Decimal,
    given: Option<LedgerId>,
) -> Result<Option<LedgerId>, BadPick> {
    let Some(id) = given else {
        return Ok(pick_ledger(ledgers, kind, percent));
    };
    let bad = |fault| BadPick {
        ledger: id,
        kind,
        percent,
        fault,
    };
    match ledgers.iter().find(|l| l.id == id && l.kind == kind) {
        None => Err(bad(PickFault::NotOfKind)),
        Some(l) => match l.rate {
            Some(r) if r.0 != percent => Err(bad(PickFault::OtherRate(r))),
            Some(_) | None => Ok(Some(id)),
        },
    }
}

/// The words for a ledger given for a head that cannot take it.
fn bad_pick_reason(books: &Books, bad: &BadPick) -> String {
    let name = books
        .masters
        .ledgers
        .get(&bad.ledger)
        .map_or_else(|| format!("ledger {}", bad.ledger.0), |l| l.name.clone());
    let head = head_label(bad.kind);
    match bad.fault {
        PickFault::NotOfKind => {
            format!(
                "'{name}' is not a {head} tax ledger; choose a {head} ledger for the {head} of this invoice"
            )
        }
        PickFault::OtherRate(r) => format!(
            "'{name}' is fixed to {}% and this invoice has {head} at {}%; choose a {head} ledger of that rate or one with no fixed rate",
            r.0, bad.percent
        ),
    }
}

/// One head of an invoice at one rate, with its unrounded tax.
struct HeadRow {
    kind: TaxLedgerKind,
    taxable: Paise,
    percent: Decimal,
    unrounded: Decimal,
}

/// The heads with tax of `breakup`, per rate then in the order CGST, SGST, UTGST, IGST. `None`
/// when a head's percent cannot be worked out.
fn head_rows(breakup: &GstBreakup) -> Result<Option<Vec<HeadRow>>, MoneyError> {
    let mut by_rate: BTreeMap<Decimal, Vec<&LineTax>> = BTreeMap::new();
    for line in breakup.lines.iter().filter(|l| !l.rate_percent.is_zero()) {
        by_rate.entry(line.rate_percent).or_default().push(line);
    }
    let mut rows = Vec::new();
    for lines in by_rate.values() {
        let mut taxable = Paise::ZERO;
        for line in lines {
            taxable = taxable.checked_add(line.taxable)?;
        }
        let heads: [(TaxLedgerKind, Decimal); 4] = [
            (TaxLedgerKind::Cgst, head_sum(lines, |l| l.cgst)?),
            (TaxLedgerKind::Sgst, head_sum(lines, |l| l.sgst)?),
            (TaxLedgerKind::Utgst, head_sum(lines, |l| l.utgst)?),
            (TaxLedgerKind::Igst, head_sum(lines, |l| l.igst)?),
        ];
        for (kind, unrounded) in heads {
            if unrounded.is_zero() {
                continue;
            }
            let Some(percent) = unrounded
                .checked_mul(Decimal::ONE_HUNDRED)
                .and_then(|x| x.checked_div(taxable.to_rupees()))
            else {
                return Ok(None);
            };
            rows.push(HeadRow {
                kind,
                taxable,
                percent: percent.normalize(),
                unrounded,
            });
        }
    }
    Ok(Some(rows))
}

/// The heads of the invoice that several ledgers fit, one question per head and rate; rates of a
/// head whose candidates are the same ledgers share one question. Each carries the ledger `picks`
/// gives when that is one of its candidates (a pick for anything else is not carried). A head and
/// rate with fewer than two candidates is not listed: there is nothing to choose between.
pub(crate) fn tax_questions(
    books: &Books,
    breakup: &GstBreakup,
    ledgers: &[TaxLedger],
    picks: &TaxLedgerPicks,
) -> Result<Vec<TaxLedgerQuestion>, MoneyError> {
    let Some(rows) = head_rows(breakup)? else {
        return Ok(Vec::new());
    };
    let mut out: Vec<TaxLedgerQuestion> = Vec::new();
    for row in &rows {
        let pool = candidate_pool(ledgers, row.kind, row.percent);
        if pool.len() < 2 {
            continue;
        }
        let same = out.iter_mut().find(|q| {
            q.kind == row.kind && q.candidates.iter().map(|c| c.id).eq(pool.iter().copied())
        });
        if let Some(q) = same {
            q.rates.push(row.percent);
            continue;
        }
        let candidates: Vec<TaxLedgerCandidate> = pool
            .iter()
            .filter_map(|id| {
                let ledger = books.masters.ledgers.get(id)?;
                Some(TaxLedgerCandidate {
                    id: *id,
                    name: ledger.name.clone(),
                    rate_percent: ledger.tax.and_then(|t| t.rate_percent),
                })
            })
            .collect();
        let chosen = picks
            .of(row.kind, row.percent)
            .filter(|id| pool.contains(id));
        out.push(TaxLedgerQuestion {
            kind: row.kind,
            head: head_label(row.kind).to_owned(),
            rates: vec![row.percent],
            candidates,
            chosen,
        });
    }
    Ok(out)
}

/// The heads of the invoice that no ledger fits, each once with its rates.
fn missing_heads(
    books: &Books,
    breakup: &GstBreakup,
    ledgers: &[TaxLedger],
) -> Result<Vec<MissingTaxLedger>, MoneyError> {
    let mut out: Vec<MissingTaxLedger> = Vec::new();
    for row in head_rows(breakup)?.unwrap_or_default() {
        if !candidate_pool(ledgers, row.kind, row.percent).is_empty() {
            continue;
        }
        if let Some(seen) = out.iter_mut().find(|m| m.kind == row.kind) {
            seen.rates.push(row.percent);
            continue;
        }
        let head = head_label(row.kind);
        let called = |name: &str| name.trim().eq_ignore_ascii_case(head);
        let same_name = books
            .masters
            .ledgers
            .values()
            .find(|l| called(&l.name) || l.aliases.iter().any(|a| called(a)))
            .map(|l| l.id);
        out.push(MissingTaxLedger {
            kind: row.kind,
            head: head.to_owned(),
            rates: vec![row.percent],
            same_name,
        });
    }
    Ok(out)
}

/// The tax of one head over the lines of one rate: unrounded sum in rupees.
fn head_sum(lines: &[&LineTax], pick: impl Fn(&LineTax) -> Decimal) -> Result<Decimal, MoneyError> {
    let mut sum = Decimal::ZERO;
    for line in lines {
        sum = sum.checked_add(pick(line)).ok_or(MoneyError::Overflow)?;
    }
    Ok(sum)
}

/// The block to store: one line per head and rate. `None` when a ledger cannot be chosen or the
/// per-rate rounding does not add up to the engine's head totals (nothing is then stored).
fn stored_gst(
    breakup: &GstBreakup,
    ledgers: &[TaxLedger],
) -> Result<Option<StoredGst>, MoneyError> {
    Ok(
        match stored_gst_picked(breakup, ledgers, &TaxLedgerPicks::default())? {
            StoredOutcome::Stored(stored) => Some(stored),
            StoredOutcome::NoChoice | StoredOutcome::Refused(_) => None,
        },
    )
}

/// [`stored_gst`] with the ledgers `picks` gives for the heads (round s77).
fn stored_gst_picked(
    breakup: &GstBreakup,
    ledgers: &[TaxLedger],
    picks: &TaxLedgerPicks,
) -> Result<StoredOutcome, MoneyError> {
    let Some(rows) = head_rows(breakup)? else {
        return Ok(StoredOutcome::NoChoice);
    };
    let mut out: Vec<GstLine> = Vec::new();
    let mut exact: Vec<Decimal> = Vec::new();
    for row in rows {
        let ledger = match chosen_ledger(
            ledgers,
            row.kind,
            row.percent,
            picks.of(row.kind, row.percent),
        ) {
            Ok(Some(ledger)) => ledger,
            Ok(None) => return Ok(StoredOutcome::NoChoice),
            Err(bad) => return Ok(StoredOutcome::Refused(bad)),
        };
        out.push(GstLine {
            ledger,
            kind: row.kind,
            taxable: row.taxable,
            rate_percent: Rate(row.percent),
            tax: Paise::ZERO,
        });
        exact.push(row.unrounded);
    }
    // The rows of a head add up to its tax on the voucher.
    for (kind, total) in [
        (TaxLedgerKind::Cgst, breakup.totals.cgst),
        (TaxLedgerKind::Sgst, breakup.totals.sgst),
        (TaxLedgerKind::Utgst, breakup.totals.utgst),
        (TaxLedgerKind::Igst, breakup.totals.igst),
    ] {
        let parts: Vec<Decimal> = out
            .iter()
            .zip(&exact)
            .filter(|(l, _)| l.kind == kind)
            .map(|(_, part)| *part)
            .collect();
        let taxes = rounded_shares(&parts, total)?;
        for (line, tax) in out.iter_mut().filter(|l| l.kind == kind).zip(taxes) {
            line.tax = tax;
        }
    }
    if !agrees_with_totals(&out, breakup)? {
        return Ok(StoredOutcome::NoChoice);
    }
    Ok(StoredOutcome::Stored(StoredGst {
        pack_version: breakup.pack_version.clone(),
        lines: out,
        round_off: breakup.round_off,
    }))
}

/// `true` when the stored lines add up, per head, to the engine's rounded head totals.
fn agrees_with_totals(lines: &[GstLine], breakup: &GstBreakup) -> Result<bool, MoneyError> {
    let totals = &breakup.totals;
    for (kind, want) in [
        (TaxLedgerKind::Cgst, totals.cgst),
        (TaxLedgerKind::Sgst, totals.sgst),
        (TaxLedgerKind::Utgst, totals.utgst),
        (TaxLedgerKind::Igst, totals.igst),
    ] {
        let mut sum = Paise::ZERO;
        for line in lines.iter().filter(|l| l.kind == kind) {
            sum = sum.checked_add(line.tax)?;
        }
        if sum != want {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(crate) fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRare::new(),
    }
}

/// The invoice-rounding ledger (reserved role [`ReservedLedger::InvoiceRounding`]), if the masters
/// have one.
fn rounding_ledger(books: &Books) -> Option<LedgerId> {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.reserved == Some(ReservedLedger::InvoiceRounding))
        .map(|l| l.id)
}

/// The bill allocations of the party line, for an invoice value `total` on `side`.
///
/// A party that is not bill-wise has none (and takes none). A bill-wise party with no typed
/// references gets one New Ref for the whole value with the master's credit days. Typed references
/// are resolved as [`PartyBill`] says.
#[expect(
    clippy::too_many_lines,
    reason = "one pass over the typed references, with a refusal per rule; splitting it would scatter one rule"
)]
pub(crate) fn party_bills(
    books: &Books,
    party: LedgerId,
    total: Paise,
    side: DrCr,
    typed: &[PartyBill],
) -> Result<Outcome<Vec<BillAllocation>>, GstError> {
    let Some(master) = books.masters.ledgers.get(&party) else {
        return Ok(Outcome::unsupported(
            "bill references",
            format!("party ledger {} does not exist", party.0),
        ));
    };
    let Some(config) = master.bill_wise else {
        if typed.is_empty() {
            return Ok(Outcome::Value(Vec::new()));
        }
        return Ok(Outcome::unsupported(
            "bill references on a party that is not bill-wise",
            format!(
                "'{}' does not track bills; turn bill-wise on in its master or remove the references",
                master.name
            ),
        ));
    };
    let amount = |paise: Paise| SignedAmount {
        amount: paise,
        side,
    };
    if typed.is_empty() {
        return Ok(Outcome::Value(vec![BillAllocation {
            kind: BillRefKind::New,
            name: String::new(),
            due_date: None,
            credit_days: config.default_credit_days,
            amount: amount(total),
        }]));
    }
    let blanks = typed.iter().filter(|b| b.amount.is_none()).count();
    if blanks > 1 {
        return Ok(Outcome::unsupported(
            "bill references without an amount",
            "only one reference can take the remainder of the invoice value; type the others' amounts",
        ));
    }
    let mut typed_sum = Paise::ZERO;
    for b in typed {
        if let Some(a) = b.amount {
            typed_sum = typed_sum.checked_add(a)?;
        }
    }
    let rest = total.checked_sub(typed_sum)?;
    let fits = if blanks == 1 {
        rest.get() > 0
    } else {
        rest.is_zero()
    };
    if !fits {
        // The currency FAQ (help.tallysolutions.com/currency-in-tallyprime-faq/, read
        // 2026-11-30): bills in a foreign currency whose separately rounded rupee values do not
        // add up cannot be set off together.
        let forex_note = if typed.iter().any(|b| b.forex.is_some()) {
            "; each bill in a foreign currency is rounded to the paisa on its own, and bills whose \
             rounded values do not add up cannot be set off together: change the amounts or the rate"
        } else {
            ""
        };
        return Ok(Outcome::unsupported(
            "bill references that do not add up to the invoice value",
            format!(
                "the references total Rs {} but the invoice value is Rs {}; the amounts must add up exactly{forex_note}",
                format_rupees(typed_sum),
                format_rupees(total)
            ),
        ));
    }
    let mut out = Vec::with_capacity(typed.len());
    for b in typed {
        let paise = b.amount.unwrap_or(rest);
        if paise.get() <= 0 {
            return Ok(Outcome::unsupported(
                "bill reference with no amount",
                "every reference needs an amount above zero",
            ));
        }
        let new_ref = b.kind == BillRefKind::New;
        out.push(BillAllocation {
            kind: b.kind,
            name: match b.kind {
                BillRefKind::OnAccount => String::new(),
                BillRefKind::New | BillRefKind::Against | BillRefKind::Advance => b.name.clone(),
            },
            due_date: b.due_date,
            credit_days: if b.due_date.is_none() && new_ref {
                b.credit_days.or(config.default_credit_days)
            } else {
                b.credit_days
            },
            amount: amount(paise),
        });
    }
    Ok(Outcome::Value(out))
}

/// Rupees with Indian digit grouping and two decimals, for messages.
fn format_rupees(p: Paise) -> String {
    ledgerly_core::format::format_inr(p)
}

/// The lines and block of a purchase marked reverse charge
/// (<https://help.tallysolutions.com/gst-reverse-charge-mechanism/>, read 2026-11-29): the supplier
/// charges no tax, so the invoice is the taxable value (rounded to the rupee as every invoice is)
/// with no tax lines, and the tax the company owes is [`InvoiceGst::reverse_charge`], from
/// [`ledgerly_gst::rcm::reverse_charge_for_company`] at the voucher's supply date. Anything that
/// module cannot decide (no supply date, a mark the rule pack disagrees with, a sale) is its
/// `Unsupported`.
fn reverse_charge_invoice(
    books: &Books,
    v: &Voucher,
    bills: &[PartyBill],
) -> Result<Outcome<InvoiceGst>, ApiError> {
    use ledgerly_gst::rcm::{RcmLiability, reverse_charge_for_company};
    let pack = crate::gst::bundled_pack()?;
    // Without a supply date the module refuses before it reads the rules; the voucher date only
    // selects a rule set for that refusal.
    let tos = v.rare.supply_date.unwrap_or(v.date);
    let rules = match pack.for_time_of_supply(tos) {
        Outcome::Value(rules) => rules,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let payable = match reverse_charge_for_company(v, &books.masters, &rules, &books.company)? {
        Outcome::Value(RcmLiability::Payable(p)) => p,
        Outcome::Value(RcmLiability::NotApplicable(reason)) => {
            return Ok(Outcome::unsupported(
                "a purchase marked reverse charge",
                format!(
                    "the rule pack says reverse charge does not apply ({reason:?}); clear the mark or check the supplier and the HSN/SAC"
                ),
            ));
        }
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut lines = Vec::with_capacity(payable.lines.len());
    for l in &payable.lines {
        lines.push(LineTax {
            source: l.source,
            taxability: ledgerly_model::Taxability::Taxable,
            taxable: l.taxable,
            rate_percent: l.rate_percent,
            cgst: Decimal::ZERO,
            sgst: Decimal::ZERO,
            utgst: Decimal::ZERO,
            igst: Decimal::ZERO,
            cess: Decimal::ZERO,
        });
    }
    let total = payable.taxable_total;
    let rounded = ledgerly_core::round_rupees_to_paise(
        total.to_rupees(),
        ledgerly_core::RoundingRule::HalfUpToRupee,
    )
    .map_err(GstError::from)?;
    let breakup = GstBreakup {
        pack_version: payable.pack_version.clone(),
        heads: payable.heads,
        lines,
        taxable_total: total,
        totals: ledgerly_gst::compute::TaxTotals {
            cgst: Paise::ZERO,
            sgst: Paise::ZERO,
            utgst: Paise::ZERO,
            igst: Paise::ZERO,
            cess: Paise::ZERO,
        },
        total_before_round_off: total,
        round_off: rounded.checked_sub(total).map_err(GstError::from)?,
        policy: ledgerly_gst::compute::RoundingPolicy::HeadTotalsToPaiseInvoiceToRupee,
    };
    // An item invoice takes its accounts from the stock lines: every line must be one the module
    // taxed, or the party line would leave some out.
    if v.mode == VoucherMode::ItemInvoice {
        let mut sum = Paise::ZERO;
        for l in &v.inventory_lines {
            sum = sum.checked_add(l.amount).map_err(GstError::from)?;
        }
        if sum != total {
            return Ok(Outcome::unsupported(
                "a purchase marked reverse charge",
                format!(
                    "the lines total Rs {} but the taxable value under reverse charge is Rs {}; an exempt or non-GST line on a reverse-charge purchase is not handled",
                    sum.to_rupees(),
                    total.to_rupees()
                ),
            ));
        }
    }
    let invoice = match build_invoice(books, v, breakup, bills, &all_tax_ledgers(books))? {
        Outcome::Value(i) => i,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    Ok(Outcome::Value(InvoiceGst {
        reverse_charge: Some(payable),
        // the reverse-charge box says why no tax is posted
        no_tax: None,
        ..invoice
    }))
}

/// Whether `l` is a line of an item invoice's draft that only carries the input credit mark of a
/// purchase ledger: no amount, no bills, no cost centres, no bank details, and a mark. The engine
/// replaces such lines with the ones it makes; they are never posted.
#[must_use]
pub(crate) fn is_itc_mark_only(l: &LedgerLine) -> bool {
    l.amount.amount.is_zero()
        && l.bills.is_empty()
        && l.cost.is_empty()
        && l.rare.bank.is_none()
        && l.rare.ineligible_itc.is_some()
}

/// The first ledger that two mark-only lines of the item invoice draft `v` name, if any.
fn twice_marked(v: &Voucher) -> Option<LedgerId> {
    if v.mode != VoucherMode::ItemInvoice {
        return None;
    }
    let mut seen: Vec<LedgerId> = Vec::new();
    for l in &v.ledger_lines {
        if seen.contains(&l.ledger) {
            return Some(l.ledger);
        }
        seen.push(l.ledger);
    }
    None
}

/// Builds the lines and block of an item invoice from the engine's tax, each head on the only
/// ledger that fits.
pub(crate) fn build_invoice(
    books: &Books,
    v: &Voucher,
    breakup: GstBreakup,
    bills: &[PartyBill],
    ledgers: &[TaxLedger],
) -> Result<Outcome<InvoiceGst>, GstError> {
    build_invoice_picked(
        books,
        v,
        breakup,
        bills,
        (ledgers, &TaxLedgerPicks::default()),
    )
}

/// [`build_invoice`] with the ledgers `picks` gives for the heads; `choice` is the ledgers the
/// heads may go to and the picks.
#[expect(
    clippy::too_many_lines,
    reason = "one pass that builds the lines, the per-rate rows and the party bills from one breakup"
)]
pub(crate) fn build_invoice_picked(
    books: &Books,
    v: &Voucher,
    breakup: GstBreakup,
    bills: &[PartyBill],
    choice: (&[TaxLedger], &TaxLedgerPicks),
) -> Result<Outcome<InvoiceGst>, GstError> {
    let (ledgers, picks) = choice;
    let round_ledger = if breakup.round_off.is_zero() {
        None
    } else {
        let Some(ledger) = rounding_ledger(books) else {
            return Ok(Outcome::unsupported(
                "invoice round-off line",
                format!(
                    "the engine rounds this invoice by Rs {}, and the masters have no invoice-rounding ledger to post it to (the previous accounting app sets one with the ledger type Invoice Rounding); not posted",
                    breakup.round_off.to_rupees()
                ),
            ));
        };
        Some(ledger)
    };
    let Some(side) = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .and_then(|t| tax_side(t.base))
    else {
        return Ok(Outcome::unsupported(
            "accounting lines for this voucher",
            "only sales, purchase, credit-note and debit-note invoices are taxed",
        ));
    };
    let Some(party) = v.party else {
        return Ok(Outcome::unsupported(
            "accounting lines for an invoice without a party",
            "set the party first",
        ));
    };
    let accounts = match v.mode {
        VoucherMode::ItemInvoice => item_accounts(v)?,
        VoucherMode::AccountingInvoice => particulars(books, v, party, side, &breakup)?,
        VoucherMode::AsVoucher => {
            return Ok(Outcome::unsupported(
                "accounting lines for a voucher entered as plain Dr/Cr lines",
                "only invoices get their lines from the tax engine",
            ));
        }
    };
    let accounts = match accounts {
        Outcome::Value(accounts) => accounts,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    if let Some(twice) = twice_marked(v) {
        let name = books
            .masters
            .ledgers
            .get(&twice)
            .map_or_else(|| format!("ledger {}", twice.0), |l| l.name.clone());
        return Ok(Outcome::unsupported(
            "input credit mark of an item invoice",
            format!("ledger `{name}` is marked for input credit twice; mark it once"),
        ));
    }
    let account_sums = accounts.clone();
    let stored = match stored_gst_picked(&breakup, ledgers, picks)? {
        StoredOutcome::Stored(stored) => stored,
        StoredOutcome::NoChoice => {
            let missing = missing_heads(books, &breakup, ledgers)?;
            if !missing.is_empty() {
                return Ok(Outcome::unsupported(
                    "tax ledgers that are not in the books",
                    missing_reason(&missing),
                ));
            }
            return Ok(Outcome::unsupported(
                "choice of tax ledgers",
                "each tax head needs exactly one ledger of its kind (or one ledger of that kind with the head's rate); keep one CGST, SGST/UTGST and IGST ledger, or give rate-specific ledgers",
            ));
        }
        StoredOutcome::Refused(bad) => {
            return Ok(Outcome::unsupported(
                "the tax ledger chosen",
                bad_pick_reason(books, &bad),
            ));
        }
    };
    let mut tax_total = Paise::ZERO;
    for tax_line in &stored.lines {
        tax_total = tax_total.checked_add(tax_line.tax)?;
    }
    let before_round = breakup.taxable_total.checked_add(tax_total)?;
    let invoice_total = before_round.checked_add(breakup.round_off)?;
    let party_bills = match party_bills(books, party, invoice_total, side.opposite(), bills)? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
    };
    let mut party_line = line(
        party,
        SignedAmount {
            amount: invoice_total,
            side: side.opposite(),
        },
    );
    party_line.bills = party_bills.into();
    let mut lines = vec![party_line];
    for (index, (ledger, amount)) in accounts.into_iter().enumerate() {
        let mut account = line(ledger, SignedAmount { amount, side });
        match account_cost(books, v, index, ledger, amount)? {
            Outcome::Value(cost) => account.cost = cost.into(),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        }
        // The user's input credit mark (and its reason) goes to the line the engine makes: an
        // accounting invoice's particular carries it for its own line; an item invoice's draft
        // holds it on a mark-only line of the purchase ledger the items post to. The eligibility
        // rule reads it on the line the engine makes.
        let typed = match v.mode {
            VoucherMode::AccountingInvoice => {
                v.ledger_lines.get(index).filter(|l| l.ledger == ledger)
            }
            VoucherMode::ItemInvoice => v.ledger_lines.iter().find(|l| l.ledger == ledger),
            VoucherMode::AsVoucher => None,
        }
        .filter(|l| l.rare.ineligible_itc.is_some() || l.rare.ineligible_reason.is_some());
        if let Some(typed) = typed {
            account.rare.ineligible_itc = typed.rare.ineligible_itc;
            account.rare.ineligible_reason = typed.rare.ineligible_reason;
        }
        lines.push(account);
    }
    for tax_line in &stored.lines {
        lines.push(line(
            tax_line.ledger,
            SignedAmount {
                amount: tax_line.tax,
                side,
            },
        ));
    }
    if let Some(ledger) = round_ledger {
        // The party line carries the round-off, so a positive one makes the party side bigger and
        // the rounding ledger takes the tax side; a negative one takes the party's side.
        let magnitude = breakup.round_off.checked_abs()?;
        let on_tax_side = !breakup.round_off.is_negative();
        let round_side = if on_tax_side { side } else { side.opposite() };
        lines.push(line(
            ledger,
            SignedAmount {
                amount: magnitude,
                side: round_side,
            },
        ));
    }
    let forex = match v.mode {
        VoucherMode::ItemInvoice => {
            match crate::invoice_forex::party_forex(v, &lines, &account_sums, bills)? {
                Outcome::Value(f) => f,
                Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            }
        }
        VoucherMode::AccountingInvoice | VoucherMode::AsVoucher => {
            if bills.iter().any(|b| b.forex.is_some()) {
                return Ok(Outcome::unsupported(
                    "a bill in a foreign currency",
                    "only an item invoice priced in a foreign currency takes bills in that \
                     currency here; type the bill amounts in rupees",
                ));
            }
            Vec::new()
        }
    };
    let rate_rows = rate_rows(&breakup)?;
    let with_lines = Voucher {
        ledger_lines: lines.clone().into(),
        ..v.clone()
    };
    let eligible_itc = crate::itc_draft::eligible_itc(books, &with_lines, &breakup)?;
    let no_tax = no_tax_supplier(v, &books.masters)?;
    Ok(Outcome::Value(InvoiceGst {
        breakup,
        invoice_total,
        ledger_lines: lines,
        stored,
        rate_rows,
        eligible_itc,
        reverse_charge: None,
        no_tax,
        forex,
    }))
}

/// Per-rate sums of one voucher: taxable value and the unrounded tax of each head.
#[derive(Default)]
struct RateSums {
    taxable: Paise,
    cgst: Decimal,
    sgst: Decimal,
    utgst: Decimal,
    igst: Decimal,
}

/// The tax box rows of `breakup`: for each rate (ascending) the heads with tax, each summed over
/// the lines at that rate and rounded so that a head's rows add up to its total ([`rounded_shares`]).
/// Empty when they do not, so the box never shows rows that disagree with what the invoice posts.
fn rate_rows(breakup: &GstBreakup) -> Result<Vec<RateRow>, GstError> {
    let mut by_rate: BTreeMap<Decimal, RateSums> = BTreeMap::new();
    for l in &breakup.lines {
        let sums = by_rate.entry(l.rate_percent.normalize()).or_default();
        sums.taxable = sums.taxable.checked_add(l.taxable)?;
        sums.cgst = sums.cgst.checked_add(l.cgst).ok_or(MoneyError::Overflow)?;
        sums.sgst = sums.sgst.checked_add(l.sgst).ok_or(MoneyError::Overflow)?;
        sums.utgst = sums
            .utgst
            .checked_add(l.utgst)
            .ok_or(MoneyError::Overflow)?;
        sums.igst = sums.igst.checked_add(l.igst).ok_or(MoneyError::Overflow)?;
    }
    let two = Decimal::from(2);
    let t = &breakup.totals;
    let shares = |total: Paise, of: fn(&RateSums) -> Decimal| {
        rounded_shares(&by_rate.values().map(of).collect::<Vec<_>>(), total)
    };
    let mut parts = [
        shares(t.cgst, |s| s.cgst)?.into_iter(),
        shares(t.sgst, |s| s.sgst)?.into_iter(),
        shares(t.utgst, |s| s.utgst)?.into_iter(),
        shares(t.igst, |s| s.igst)?.into_iter(),
    ];
    let mut rows = Vec::new();
    let (mut cgst, mut sgst, mut utgst, mut igst) =
        (Paise::ZERO, Paise::ZERO, Paise::ZERO, Paise::ZERO);
    for (rate, sums) in &by_rate {
        let half = rate.checked_div(two).ok_or(MoneyError::Overflow)?;
        let heads = [
            ("CGST", half, sums.cgst, &mut cgst),
            ("SGST", half, sums.sgst, &mut sgst),
            ("UTGST", half, sums.utgst, &mut utgst),
            ("IGST", *rate, sums.igst, &mut igst),
        ];
        for ((head, head_rate, unrounded, total), part) in heads.into_iter().zip(&mut parts) {
            let amount = part.next().unwrap_or_default();
            if unrounded.is_zero() {
                continue;
            }
            *total = total.checked_add(amount)?;
            rows.push(RateRow {
                head: head.to_owned(),
                rate_percent: head_rate,
                taxable: sums.taxable,
                amount,
            });
        }
    }
    if cgst == t.cgst && sgst == t.sgst && utgst == t.utgst && igst == t.igst {
        Ok(rows)
    } else {
        Ok(Vec::new())
    }
}

/// The sales or purchase ledgers of an item invoice, with the sum of its inventory lines on each.
pub(crate) fn item_accounts(v: &Voucher) -> Result<Outcome<Vec<(LedgerId, Paise)>>, GstError> {
    let mut accounts: BTreeMap<LedgerId, Paise> = BTreeMap::new();
    for inventory in &v.inventory_lines {
        let Some(ledger) = inventory.ledger else {
            return Ok(Outcome::unsupported(
                "accounting lines for an inventory line without a ledger",
                "every line needs the sales or purchase ledger it posts to",
            ));
        };
        let sum = accounts.entry(ledger).or_insert(Paise::ZERO);
        *sum = sum.checked_add(inventory.amount)?;
    }
    Ok(Outcome::Value(accounts.into_iter().collect()))
}

/// The cost centres of account line `index` of invoice `v`, on `ledger` for `amount`: an item
/// invoice's are its item lines' ([`item_ledger_cost`]); an accounting invoice's (or an
/// as-voucher entry's) particular keeps the cost centres typed on it (round s49), as any ledger
/// line with cost centres applicable takes them
/// (help.tallysolutions.com/tally-prime/financial-controlling/cost-centre-or-profit-centre-tally/,
/// read 2026-11-29). The engine checks on posting that each category adds up to the line.
///
/// The accounts of an accounting invoice are its particulars in typed order, one for one.
///
/// # Errors
/// As [`item_ledger_cost`].
pub(crate) fn account_cost(
    books: &Books,
    v: &Voucher,
    index: usize,
    ledger: LedgerId,
    amount: Paise,
) -> Result<Outcome<Vec<CostAllocation>>, GstError> {
    match v.mode {
        VoucherMode::ItemInvoice => item_ledger_cost(books, v, ledger, amount),
        VoucherMode::AccountingInvoice | VoucherMode::AsVoucher => Ok(Outcome::Value(
            v.ledger_lines
                .get(index)
                .filter(|l| l.ledger == ledger)
                .map_or_else(Vec::new, |l| l.cost.to_vec()),
        )),
    }
}

/// The cost centres of the `ledger` line, of `amount`, that item invoice `v` posts (round s47):
/// the parts of its item lines on that ledger (`LineRefs::cost`, the Cost Centre Allocations each
/// item's sales or purchase ledger takes; help.tallysolutions.com/tally-prime/sales-process/salesperson-details-collection-commission-tally/,
/// read 2026-12-07), added up centre by centre. None for any other voucher.
///
/// `Unsupported` when the parts of a category do not add up to the line: some item lines on the
/// ledger are allocated in it and others are not, and the line cannot carry only part of itself.
pub(crate) fn item_ledger_cost(
    books: &Books,
    v: &Voucher,
    ledger: LedgerId,
    amount: Paise,
) -> Result<Outcome<Vec<CostAllocation>>, GstError> {
    if v.mode != VoucherMode::ItemInvoice {
        return Ok(Outcome::Value(Vec::new()));
    }
    let mut parts: BTreeMap<(ledgerly_core::CostCategoryId, ledgerly_core::CostCentreId), Paise> =
        BTreeMap::new();
    let mut by_category: BTreeMap<ledgerly_core::CostCategoryId, Paise> = BTreeMap::new();
    for item in v
        .inventory_lines
        .iter()
        .filter(|l| l.ledger == Some(ledger))
    {
        for a in &item.refs.cost {
            let sum = parts.entry((a.category, a.centre)).or_insert(Paise::ZERO);
            *sum = sum.checked_add(a.amount)?;
            let total = by_category.entry(a.category).or_insert(Paise::ZERO);
            *total = total.checked_add(a.amount)?;
        }
    }
    for (category, total) in &by_category {
        if *total != amount {
            let name = |id: LedgerId| {
                books
                    .masters
                    .ledgers
                    .get(&id)
                    .map_or_else(|| format!("ledger {}", id.0), |l| l.name.clone())
            };
            let category = books.masters.cost_categories.get(category).map_or_else(
                || format!("cost category {}", category.0),
                |c| c.name.clone(),
            );
            return Ok(Outcome::unsupported(
                format!("cost centres of the line on '{}'", name(ledger)),
                format!(
                    "the item lines posting to it are allocated Rs {} in '{category}' and the line \
                     is Rs {}; give every item line posting to it its cost centres in \
                     '{category}', or none",
                    total.to_rupees(),
                    amount.to_rupees()
                ),
            ));
        }
    }
    Ok(Outcome::Value(
        parts
            .into_iter()
            .map(|((category, centre), amount)| CostAllocation {
                category,
                centre,
                amount,
            })
            .collect(),
    ))
}

/// The particulars of an accounting invoice, as typed, in order. Each must be on the tax side,
/// on a ledger with a GST classification, and neither the party nor a tax ledger: the party line
/// is the engine's taxable value plus tax, so a particular the engine does not tax would be left
/// out of it, and the tax lines are the engine's own. Their sum must be the engine's taxable value.
fn particulars(
    books: &Books,
    v: &Voucher,
    party: LedgerId,
    side: DrCr,
    breakup: &GstBreakup,
) -> Result<Outcome<Vec<(LedgerId, Paise)>>, GstError> {
    let refuse = |reason: String| {
        Ok(Outcome::unsupported(
            "accounting lines for this accounting invoice",
            reason,
        ))
    };
    if v.ledger_lines.is_empty() {
        return refuse("type at least one ledger under Particulars".to_owned());
    }
    let mut out = Vec::with_capacity(v.ledger_lines.len());
    let mut sum = Paise::ZERO;
    for l in &v.ledger_lines {
        let Some(ledger) = books.masters.ledgers.get(&l.ledger) else {
            return refuse(format!("ledger {} does not exist", l.ledger.0));
        };
        if l.ledger == party {
            return refuse(format!(
                "'{}' is the party; it is not a particular",
                ledger.name
            ));
        }
        if ledger.tax.is_some() {
            return refuse(format!(
                "'{}' is a tax ledger; the engine adds the tax lines itself",
                ledger.name
            ));
        }
        if ledger.gst.is_none() {
            return refuse(format!(
                "'{}' has no GST classification, so the engine does not tax it and the party line would leave it out; set its GST details in the ledger master",
                ledger.name
            ));
        }
        if l.amount.side != side {
            return refuse(format!(
                "'{}' is on the {:?} side; this kind of invoice posts its particulars on the {side:?} side",
                ledger.name, l.amount.side
            ));
        }
        sum = sum.checked_add(l.amount.amount)?;
        out.push((l.ledger, l.amount.amount));
    }
    if sum != breakup.taxable_total {
        return refuse(format!(
            "the particulars total Rs {} but the engine's taxable value is Rs {}",
            sum.to_rupees(),
            breakup.taxable_total.to_rupees()
        ));
    }
    Ok(Outcome::Value(out))
}

/// Every GST tax ledger of the masters.
pub(crate) fn all_tax_ledgers(books: &Books) -> Vec<TaxLedger> {
    masters_tax_ledgers(&books.masters)
}

/// Every GST tax ledger of `masters`.
pub(crate) fn masters_tax_ledgers(masters: &ledgerly_model::Masters) -> Vec<TaxLedger> {
    masters
        .ledgers
        .values()
        .filter_map(|l| {
            let tax = l.tax?;
            is_gst_head(tax.kind).then_some(TaxLedger {
                id: l.id,
                kind: tax.kind,
                rate: tax.rate_percent,
            })
        })
        .collect()
}
