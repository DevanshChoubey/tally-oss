//! Changing the open company's own details ("Alter company", round s30, UX review F-25).
//!
//! The product opens a company's details for alteration from its Company menu; the help page also
//! says that changing the financial year or the date the books begin is not recommended once there
//! is data (<https://help.tallysolutions.com/company-faq-tally/>, read 2026-12-05). Here:
//!
//! - the financial year's start never changes (the setup screen says so);
//! - the date the books begin changes only while the books are empty: every opening balance is
//!   stated on it;
//! - the state changes only while no voucher carries GST: it decides between central plus state
//!   tax and integrated tax, and every return is worked out from it;
//! - the type a registration started as (regular or composition) changes only while no voucher
//!   carries GST: every return is worked out from it; and never to composition over a period whose
//!   GSTR-1 or GSTR-3B is marked filed. A change from a later day is recorded by
//!   [`crate::Api::record_registration_change`], never here;
//! - a GSTIN that a voucher records (round s110) or a godown is under (round s111) stays;
//! - a feature in use cannot be switched off, so no screen hides what the books hold.
//!
//! Only the administrator alters a company when users are on ("Company Alteration which are
//! reserved for the Administrator", see [`crate::security`]).

use ledgerly_core::{Gstin, Outcome};
use ledgerly_model::voucher_registration::voucher_name;
use ledgerly_model::{
    Books, Company, Flag, GodownPlace, GstRegistration, GstTypeChange, VoucherStatus,
};
use ledgerly_store::Event;
use ledgerly_store::commit::COMPANY_RECORD_KEY;

use crate::error::ApiError;
use crate::facade::Api;
use crate::registration_address::address_refusal;

impl Api {
    /// Replaces the company's own record with `company`, as one audited change. Nothing is written
    /// when nothing changed.
    ///
    /// `Unsupported`, with the reason, when the change is one the books do not allow (see the
    /// module's rules).
    ///
    /// # Errors
    /// [`ApiError::AccessDenied`] when the signed-in user may not alter the company;
    /// [`ApiError::Store`] when the change cannot be committed.
    pub fn alter_company(&mut self, company: &Company) -> Result<Outcome<()>, ApiError> {
        let books = match self.books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if &books.company == company {
            return Ok(Outcome::Value(()));
        }
        if let Some(reason) = refusal(&books, company) {
            return Ok(Outcome::unsupported("Company details", reason));
        }
        for old in &books.company.registrations {
            let new = company.registrations.iter().find(|r| r.gstin == old.gstin);
            if let Some(new) = new
                && let Some(reason) = self.filed_as_regular(old, new)?
            {
                return Ok(Outcome::unsupported("Company details", reason));
            }
        }
        self.commit_company(&books.company, company)?;
        Ok(Outcome::Value(()))
    }

    /// Commits the company's record changed from `before` to `after`, as one audited change.
    pub(crate) fn commit_company(
        &mut self,
        before: &Company,
        after: &Company,
    ) -> Result<(), ApiError> {
        let event = Event::SettingChanged {
            key: COMPANY_RECORD_KEY.to_owned(),
            before: record(before)?,
            after: record(after)?,
        };
        let actor = self.actor().clone();
        self.commit_as(&[event], &actor)?;
        Ok(())
    }
}

fn record(company: &Company) -> Result<String, ApiError> {
    serde_json::to_string(company).map_err(|e| {
        ApiError::Store(ledgerly_store::StoreError::Encoding(format!(
            "company record: {e}"
        )))
    })
}

/// Why `new` cannot replace the company of `books`, or `None`.
fn refusal(books: &Books, new: &Company) -> Option<String> {
    let old = &books.company;
    if new.id != old.id {
        return Some("these are the details of another company".to_owned());
    }
    if new.name.trim().is_empty() {
        return Some("the company needs a name".to_owned());
    }
    if new.fy_start != old.fy_start {
        return Some("the financial year's start cannot change".to_owned());
    }
    if new.books_begin != old.books_begin {
        if !is_empty(books) {
            return Some(
                "the date the books begin cannot change once there are vouchers or opening \
                 balances: every opening balance is stated on that date"
                    .to_owned(),
            );
        }
        let year = ledgerly_core::FinancialYear {
            start: old.fy_start,
        };
        if !year.period().is_ok_and(|p| p.contains(new.books_begin)) {
            return Some("the books must begin inside the financial year".to_owned());
        }
    }
    if new.state != old.state && books.vouchers.values().any(|v| v.gst.is_some()) {
        return Some(
            "the state cannot change once vouchers carry GST: it decides which taxes they and the \
             returns have"
                .to_owned(),
        );
    }
    let changes = |c: &Company| -> Vec<GstTypeChange> {
        let all = c.registrations.iter().flat_map(|r| &r.type_changes);
        all.copied().collect()
    };
    if changes(new) != changes(old) {
        return Some(
            "a change of registration type from a day is recorded or removed on its own, not with \
             the company's details"
                .to_owned(),
        );
    }
    let composition = |c: &Company| c.registrations.first().map(|r| r.composition);
    if composition(new) != composition(old)
        && composition(new).is_some()
        && composition(old).is_some()
        && books.vouchers.values().any(|v| v.gst.is_some())
    {
        return Some(
            "the registration type cannot change for all periods once vouchers carry GST: every \
             return is worked out from it; record a change from a day instead"
                .to_owned(),
        );
    }
    registration_refusal(new)
        .or_else(|| address_refusal(new))
        .or_else(|| held_registration_refusal(books, new))
        .or_else(|| feature_refusal(books, new))
}

/// Whether nothing is stated on the day the books begin, or after it.
fn is_empty(books: &Books) -> bool {
    let m = &books.masters;
    books.vouchers.is_empty()
        && m.opening_bills.is_empty()
        && m.ledgers.values().all(|l| l.opening.amount.is_zero())
        && m.stock_items.values().all(|i| i.opening.is_empty())
}

/// The GSTIN's own state must be the registration's, and the first registration the company's.
fn registration_refusal(new: &Company) -> Option<String> {
    let wrong = |r: &&GstRegistration| r.gstin.state() != Some(r.state);
    if let Some(r) = new.registrations.iter().find(wrong) {
        return Some(format!(
            "the GSTIN {} is not of {}",
            r.gstin.as_str(),
            r.state.name()
        ));
    }
    match new.registrations.first() {
        Some(r) if r.state != new.state => Some(format!(
            "the GSTIN is registered in {}, and the company's state is {}",
            r.state.name(),
            new.state.name()
        )),
        Some(_) | None => None,
    }
}

/// The registrations of a company with several GSTINs (round s110): each GSTIN once; one that a
/// voucher records, or a godown is under, stays; and the State and type of one kept after the first do not change once
/// vouchers carry GST (the first is checked with the company's own State and type).
fn held_registration_refusal(books: &Books, new: &Company) -> Option<String> {
    for (i, r) in new.registrations.iter().enumerate() {
        if new
            .registrations
            .iter()
            .skip(i.saturating_add(1))
            .any(|s| s.gstin == r.gstin)
        {
            return Some(format!("the GSTIN {} is entered twice", r.gstin));
        }
    }
    let held = |gstin: &Gstin| new.registrations.iter().find(|r| r.gstin == *gstin);
    for v in books.vouchers.values() {
        if let Some(gstin) = &v.rare.gst_registration
            && held(gstin).is_none()
        {
            return Some(format!(
                "the GSTIN {gstin} cannot be changed or removed: {} records it",
                voucher_name(v)
            ));
        }
    }
    for g in books.masters.godowns.values() {
        if let Some(GodownPlace::Registration(gstin)) = &g.gst_place
            && held(gstin).is_none()
        {
            return Some(format!(
                "the GSTIN {gstin} cannot be changed or removed: the godown {} is under it; alter \
                 the godown first",
                g.name
            ));
        }
    }
    let taxed = || books.vouchers.values().any(|v| v.gst.is_some());
    books
        .company
        .registrations
        .iter()
        .skip(1)
        .filter_map(|old| held(&old.gstin).map(|now| (old, now)))
        .find(|(old, now)| {
            old.type_changes != now.type_changes || (old.composition != now.composition && taxed())
        })
        .map(|(old, _)| {
            format!(
                "the registration type of {} cannot change for all periods once vouchers carry \
                 GST: every return is worked out from it; record a change from a day instead",
                old.gstin
            )
        })
}

/// Why the features of `new` cannot be, or `None`.
fn feature_refusal(books: &Books, new: &Company) -> Option<String> {
    if let Err(e) = new.features.validate(new) {
        return Some(e.to_string());
    }
    let old = &books.company.features;
    [
        (Flag::Inventory, "inventory", "stock items"),
        (Flag::Godowns, "godowns", "more than one godown"),
        (Flag::Batches, "batches", "batches"),
        (Flag::CostCentres, "cost centres", "cost centres"),
        (
            Flag::BillWise,
            "bill-wise details",
            "ledgers kept bill by bill",
        ),
        (Flag::Gst, "GST", "vouchers with GST"),
        (
            Flag::OptionalVouchers,
            "optional vouchers",
            "optional vouchers",
        ),
        (
            Flag::PostDated,
            "post-dated vouchers",
            "post-dated vouchers",
        ),
    ]
    .into_iter()
    .find(|(flag, _, _)| {
        old.is_enabled(*flag) && !new.features.is_enabled(*flag) && in_use(books, *flag)
    })
    .map(|(_, name, what)| format!("{name} cannot be switched off: the books hold {what}"))
}

/// Whether the books hold something that `flag` is for.
fn in_use(books: &Books, flag: Flag) -> bool {
    let m = &books.masters;
    let status = |s: VoucherStatus| books.vouchers.values().any(|v| v.status == s);
    match flag {
        Flag::Inventory => !m.stock_items.is_empty(),
        Flag::Godowns => m.godowns.len() > 1,
        Flag::Batches => !m.batches.is_empty(),
        Flag::CostCentres => !m.cost_centres.is_empty(),
        Flag::BillWise => m.ledgers.values().any(|l| l.bill_wise.is_some()),
        Flag::Gst => books.vouchers.values().any(|v| v.gst.is_some()),
        // The bank lines matched so far stay matched, and a line that holds a billed quantity shows
        // it whatever the switch says.
        Flag::BankReconciliation | Flag::ActualBilled => false,
        Flag::OptionalVouchers => status(VoucherStatus::Optional),
        Flag::PostDated => status(VoucherStatus::PostDated),
    }
}
