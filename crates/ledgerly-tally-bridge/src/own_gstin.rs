//! Which of the company's GSTINs an imported voucher belongs to (round s110).
//!
//! The Voucher object has a String field `CMPGSTIN`, the company's own GSTIN on the voucher (row
//! 129 of <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-12-21;
//! `PartyGSTIN`, row 139, is the other party's). The pull asks for it and a file may hold it.
//!
//! - It is recorded on the voucher when the company has several GSTINs and it is one of them. In a
//!   company with one, which every voucher belongs to, the tag says nothing more and is dropped.
//! - One kept as a tag while the company did not hold it stays as it is once the company does, in
//!   a company with that GSTIN alone: nothing reads it, and taking it off would alter every voucher
//!   of the source, and a lock on their period would refuse the whole pull.
//! - One that is not the company's is never recorded. It stays with the voucher's other tags, and
//!   the import says how many vouchers name it.
//! - A GSTIN already recorded here is kept, whatever the source says: a second import never erases
//!   or changes it. The import names a voucher where the two differ.

use std::collections::BTreeMap;

use ledgerly_model::cash_buyer::kept_text;
use ledgerly_model::{Company, Voucher};

use crate::import::ImportWarning;

/// The tag that holds the company's own GSTIN on a voucher.
pub const OWN_GSTIN_TAG: &str = "CMPGSTIN";

/// What the source says of the company's GSTINs that the books do not follow.
#[derive(Debug, Default)]
pub struct OwnGstins {
    /// How many vouchers name a GSTIN that is not the company's.
    unheld: BTreeMap<String, usize>,
    /// The vouchers recorded here under another GSTIN than the source gives.
    differ: Vec<ImportWarning>,
}

impl OwnGstins {
    /// Records on `v` the company's GSTIN its kept tag names. `before` is the voucher the import
    /// replaces, and `place` names it for a warning.
    pub fn record(
        &mut self,
        company: &Company,
        v: &mut Voucher,
        before: Option<&Voucher>,
        place: impl Fn() -> String,
    ) {
        let given = kept_text(v, OWN_GSTIN_TAG).map(str::to_ascii_uppercase);
        let recorded = before.and_then(|b| b.rare.gst_registration.clone());
        let found = given.as_deref().and_then(|text| {
            let mut all = company.registrations.iter().map(|r| &r.gstin);
            all.find(|own| own.as_str() == text).cloned()
        });
        if let (Some(here), Some(there)) = (&recorded, &given)
            && here.as_str() != there
        {
            self.differ.push(ImportWarning {
                place: place(),
                message: format!(
                    "the source gives GSTIN {there} of the company, but the voucher is recorded \
                     here under {here}, which was kept"
                ),
            });
        } else if let (None, Some(text)) = (&found, given) {
            let count = self.unheld.entry(text).or_default();
            *count = count.saturating_add(1);
        }
        let several = company.registrations.len() > 1;
        let own = recorded.or(if several { found.clone() } else { None });
        // One pulled before the tag was asked for is not altered to hold a tag nothing reads, nor is
        // one that holds it altered only to lose it.
        let dropped = match before {
            Some(b) if b.rare.gst_registration == own => !b.rare.extra.contains_key(OWN_GSTIN_TAG),
            Some(_) | None => found.is_some(),
        };
        if dropped && v.rare.extra.contains_key(OWN_GSTIN_TAG) {
            v.rare.extra.remove(OWN_GSTIN_TAG);
        }
        if v.rare.gst_registration != own {
            v.rare.gst_registration = own;
        }
        v.rare.shrink();
    }

    /// The warnings: one for each GSTIN that is not the company's, and one for each voucher
    /// recorded here under another.
    #[must_use]
    pub fn warnings(self) -> Vec<ImportWarning> {
        let unheld = self.unheld.into_iter().map(|(gstin, count)| ImportWarning {
            place: format!("GSTIN {gstin}"),
            message: format!(
                "{count} voucher(s) of the source belong to this GSTIN, which is not one of this \
                 company's, so it was not recorded on them. If it is the company's, add it in \
                 Setup and import again"
            ),
        });
        unheld.chain(self.differ).collect()
    }
}
