//! GST returns over the open company file: GSTR-1 with its exception buckets, the GSTR-1 JSON and
//! the GSTR-3B working. **Card W4** implements this module.
//!
//! # Rate pack
//!
//! The rate pack is `crates/ledgerly-gst/packs/rates-slabs.toml`, read at build time. It holds the
//! GST 2.0 slabs, and the pre-September-2025 slabs are pending. `gstr-rules.toml` is merged in: it
//! holds the B2CL threshold and the `itc.blocked.*` headings of CGST Act s.17(5), so [`Api::gstr3b`]
//! can tell a purchase under no blocked heading (Eligible) from one under a blocked heading
//! (Unsupported until the user marks it). The bundled packs are the only input this module reads;
//! callers that hold another pack use the `_with_pack` methods.
//!
//! # What is refused
//!
//! * [`Api::gstr1_json`] writes JSON only when every in-period voucher is `Ready` or `NotRelevant`.
//!   A voucher in any other bucket is left out of the tables, so the JSON would be a wrong return:
//!   the answer is `Unsupported`, naming the vouchers (rule A1). So is a Table 7 or Table 12 row below zero.
//! * [`Api::gstr3b_with_pack`] refuses a period with a purchase dated in it when the pack has no
//!   usable `itc.blocked.*` entry on that purchase's time of supply. Without them, credit under
//!   CGST Act s.17(5) cannot be ruled out, and the working would claim it.

use std::collections::BTreeMap;

use ledgerly_core::{Gstin, Outcome, Period, Unsupported, VoucherId};
use ledgerly_gst::advance_book::{AdvanceTables, advance_tables};
use ledgerly_gst::gstr1::{
    EcoTables, build_gstr1_hsn_split, build_gstr1_with_documents, ecommerce_tables,
};
use ledgerly_gst::gstr3b::build_gstr3b_with_facts;
use ledgerly_gst::gstr3b_amend::add_earlier;
use ledgerly_gst::itc::BLOCKED_RULE_IDS;
use ledgerly_gst::own_transfers::books_for_return;
use ledgerly_model::cash_buyer::customer_gstin_note;
use ledgerly_model::{BaseVoucherKind, Books, VoucherStatus};

use crate::error::ApiError;
use crate::facade::Api;
use crate::gstr1_sections::{b2cs_below_zero, hsn_below_zero};

pub use ledgerly_gst::gstr1::{Bucket, BucketedVoucher, HsnGap, HsnSplit};
pub use ledgerly_gst::gstr3b::{
    EcommercePays, Gstr3bTaxAmounts, Gstr3bWorking, InterIntra, InterStateRecipient,
    InterStateSupply, InwardExemptSupplies, InwardReverseCharge, ItcReverseCharge, ItcTable4,
};
pub use ledgerly_gst::pack::{RulePack, load_pack};
pub use ledgerly_gst_formats::gstr1::Gstr1;

/// The GST 2.0 slab pack bundled with the application.
pub(crate) const BUNDLED_RATE_PACK: &str =
    include_str!("../../ledgerly-gst/packs/rates-slabs.toml");

/// The GSTR-1 and input-credit rules bundled with the application (`gstr-rules.toml`): the B2CL
/// threshold and the s.17(5) blocked-credit headings. Merged with the slab pack.
pub(crate) const BUNDLED_RULES_PACK: &str =
    include_str!("../../ledgerly-gst/packs/gstr-rules.toml");

/// The notified reverse-charge classes bundled with the application (`rcm.toml`: 13/2017-CT(R) and
/// 10/2017-IT(R) as amended). Merged with the slab and rules packs.
pub(crate) const BUNDLED_RCM_PACK: &str = include_str!("../../ledgerly-gst/packs/rcm.toml");

/// A GSTR-1 return with the bucket of every in-period voucher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gstr1Return {
    /// The tables. A voucher that is not `Ready` or `NotRelevant` is left out of them.
    pub gstr1: Gstr1,
    /// Every in-period voucher and its bucket, in the order the builder gives.
    pub buckets: Vec<BucketedVoucher>,
    /// Documents of the period that Table 13 does not list and the user must add on the portal,
    /// one plain sentence for each kind (delivery notes, debit notes). Empty when there are none.
    pub table13_notes: Vec<String>,
    /// Vouchers that are in the tables and that the user should check before filing, each with the
    /// reason: the source gave a buyer's GSTIN that the customer's ledger does not have (round
    /// s110). They do not make the return incomplete, as the books cannot tell which is right.
    pub to_check: Vec<(VoucherId, String)>,
    /// Tables 11A and 11B, the tax on advances received, with the advance entries that could not
    /// be worked out.
    pub advances: AdvanceTables,
    /// Table 14, the supplies made through e-commerce operators (round s99). Empty for a company
    /// with no sale through an operator. The GSTR-1 file does not carry it.
    pub ecommerce: EcoTables,
}

impl Gstr1Return {
    /// `true` when every in-period voucher is `Ready` or `NotRelevant` and every advance is
    /// worked out, so the tables hold the whole return.
    pub fn is_complete(&self) -> bool {
        self.buckets.iter().all(|b| is_settled(b.bucket))
            && self.advances.issues.is_empty()
            && self.ecommerce.issues.is_empty()
    }
}

/// `Ready` and `NotRelevant` vouchers are settled: nothing about them is left to fix.
fn is_settled(bucket: Bucket) -> bool {
    match bucket {
        Bucket::Ready | Bucket::NotRelevant => true,
        Bucket::Mismatch | Bucket::NeedsCorrection => false,
    }
}

/// The rate pack bundled with the application.
///
/// # Errors
/// [`ApiError::Gst`] when the bundled pack does not load (a build defect).
pub(crate) fn bundled_pack() -> Result<RulePack, ApiError> {
    Ok(load_pack(BUNDLED_RATE_PACK)?
        .merge(&load_pack(BUNDLED_RULES_PACK)?)?
        .merge(&load_pack(BUNDLED_RCM_PACK)?)?)
}

/// A voucher as the user knows it: its type, number and date, never the internal id of the company
/// file (engineering rule B3, round s110).
pub(crate) fn voucher_name(books: &Books, id: VoucherId) -> String {
    let Some(v) = books.vouchers.get(&id) else {
        return "a voucher no longer in the books".to_owned();
    };
    let kind = books
        .masters
        .voucher_types
        .get(&v.type_id)
        .map_or("", |t| t.name.as_str());
    let name = match v.number.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => format!("{kind} voucher {n} dated {}", v.date),
        None => format!("{kind} voucher with no number dated {}", v.date),
    };
    name.trim_start().to_owned()
}

/// The vouchers in the tables whose source gave a GSTIN their customer's ledger does not have.
fn gstins_to_check(books: &Books, buckets: &[BucketedVoucher]) -> Vec<(VoucherId, String)> {
    let masters = &books.masters;
    buckets
        .iter()
        .filter(|b| b.in_tables)
        .filter_map(|b| {
            let v = books.vouchers.get(&b.voucher)?;
            let base = masters.voucher_types.get(&v.type_id)?.base;
            Some((b.voucher, customer_gstin_note(masters, base, v)?))
        })
        .collect()
}

/// Why a return is not complete, as an `Unsupported` that names the vouchers left out.
fn incomplete(ret: &Gstr1Return, books: &Books) -> Option<Unsupported> {
    if let Some(u) = ret.advances.refusal("GSTR-1 JSON: advances received") {
        return Some(u);
    }
    if !ret.advances.received.is_empty() || !ret.advances.adjusted.is_empty() {
        return Some(Unsupported {
            what: "GSTR-1 JSON: advances received".to_owned(),
            reason: "the file does not carry Tables 11A and 11B yet; they are shown on the GSTR-1 screen, so add them on the portal".to_owned(),
        });
    }
    if !ret.ecommerce.is_empty() {
        return Some(Unsupported {
            what: "GSTR-1 JSON: sales through an e-commerce operator".to_owned(),
            reason: "the file does not carry Table 14 yet; it is shown on the GSTR-1 screen, so add it on the portal".to_owned(),
        });
    }
    if ret.is_complete() {
        return None;
    }
    let listed: Vec<String> = ret
        .buckets
        .iter()
        .filter(|b| !is_settled(b.bucket))
        .map(|b| {
            format!(
                "{}: {}",
                voucher_name(books, b.voucher),
                b.reason.as_deref().unwrap_or("no reason was given")
            )
        })
        .collect();
    Some(Unsupported {
        what: "GSTR-1 JSON: the return is incomplete".to_owned(),
        reason: format!(
            "{} voucher(s) are not in the tables and must be fixed first; {}",
            listed.len(),
            listed.join("; ")
        ),
    })
}

/// The purchases dated in `period` need the s.17(5) entries of the pack. Each purchase's time of
/// supply is checked, and every entry in [`BLOCKED_RULE_IDS`] must be usable on it.
pub(crate) fn blocked_credit_rules(books: &Books, period: Period, pack: &RulePack) -> Outcome<()> {
    for v in books.vouchers.values() {
        let live = matches!(v.status, VoucherStatus::Regular | VoucherStatus::PostDated);
        if !live || !period.contains(v.date) {
            continue;
        }
        let is_purchase = books
            .masters
            .voucher_types
            .get(&v.type_id)
            .is_some_and(|t| t.base == BaseVoucherKind::Purchase);
        if !is_purchase {
            continue;
        }
        let tos = books.masters.rate_day(v);
        let rules = match pack.for_time_of_supply(tos) {
            Outcome::Value(rules) => rules,
            Outcome::Unsupported(u) => return Outcome::Unsupported(u),
        };
        for id in BLOCKED_RULE_IDS {
            if let Outcome::Unsupported(u) = rules.get(id) {
                return Outcome::unsupported(
                    format!("GSTR-3B: input tax credit on the purchase dated {tos}"),
                    format!(
                        "the rule pack has no usable entry for `{id}` ({}); credit under CGST Act s.17(5) cannot be ruled out, so no working is shown",
                        u.reason
                    ),
                );
            }
        }
    }
    Outcome::Value(())
}

impl Api {
    /// GSTR-1 for `gstin` and `period`, with the exception buckets, using the bundled rate pack.
    ///
    /// # Errors
    /// [`ApiError::Gst`] on a malformed master or arithmetic overflow, [`ApiError::Stale`] after
    /// a saved change whose reload failed.
    pub fn gstr1(&self, gstin: &Gstin, period: Period) -> Result<Outcome<Gstr1Return>, ApiError> {
        self.gstr1_with_pack(gstin, period, &bundled_pack()?)
    }

    /// As [`Api::gstr1`], with `pack` as the rule pack.
    ///
    /// # Errors
    /// As [`Api::gstr1`].
    pub fn gstr1_with_pack(
        &self,
        gstin: &Gstin,
        period: Period,
        pack: &RulePack,
    ) -> Result<Outcome<Gstr1Return>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        // One registration's vouchers (round s110): the parts below read the same ones. The other
        // GSTINs' godowns are not among them, so a transfer to one is looked for here.
        let view = match books_for_return(books, gstin, period, "GSTR-1")? {
            Outcome::Value(view) => view,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let books = view.as_ref();
        let mut issued = self.rcm_issued_documents(gstin, period)?;
        let table13 = crate::gstr1_table13::table13(books, period);
        issued.extend(table13.challans);
        let table13_notes = table13.notes;
        let advances = advance_tables(books, gstin, period, pack)?;
        let built = match build_gstr1_with_documents(books, gstin, period, pack, &issued)? {
            Outcome::Value(built) => built,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let ecommerce = match ecommerce_tables(books, gstin, period, pack)? {
            Outcome::Value(tables) => tables,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let (gstr1, buckets) = built;
        let to_check = gstins_to_check(books, &buckets);
        Ok(Outcome::Value(Gstr1Return {
            gstr1,
            buckets,
            table13_notes,
            to_check,
            advances,
            ecommerce,
        }))
    }

    /// GSTR-1 Table 12 in its "B2B Supplies" and "B2C Supplies" tabs for `gstin` and `period`,
    /// using the bundled rate pack; `Unsupported` before the May 2025 return period. For
    /// [`Gstr1Return::sections_with_hsn_split`].
    ///
    /// # Errors
    /// As [`Api::gstr1`].
    pub fn gstr1_hsn_split(
        &self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<Outcome<HsnSplit>, ApiError> {
        self.gstr1_hsn_split_with_pack(gstin, period, &bundled_pack()?)
    }

    /// As [`Api::gstr1_hsn_split`], with `pack` as the rule pack.
    ///
    /// # Errors
    /// As [`Api::gstr1`].
    pub fn gstr1_hsn_split_with_pack(
        &self,
        gstin: &Gstin,
        period: Period,
        pack: &RulePack,
    ) -> Result<Outcome<HsnSplit>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        Ok(build_gstr1_hsn_split(books, gstin, period, pack)?)
    }

    /// The vouchers of `ret` as the user knows them: type, number and date. A
    /// [`BucketedVoucher`] holds the internal id alone, which no screen or message shows.
    ///
    /// # Errors
    /// [`ApiError::Stale`] after a saved change whose reload failed.
    pub fn gstr1_voucher_names(
        &self,
        ret: &Gstr1Return,
    ) -> Result<BTreeMap<VoucherId, String>, ApiError> {
        let Outcome::Value(books) = self.cached_books()? else {
            return Ok(BTreeMap::new());
        };
        Ok(ret
            .buckets
            .iter()
            .map(|b| (b.voucher, voucher_name(books, b.voucher)))
            .collect())
    }

    /// [`Gstr1Return::to_check`] as one line for each voucher, by its type, number and date.
    ///
    /// # Errors
    /// As [`Api::gstr1_voucher_names`].
    pub fn gstr1_check_lines(&self, ret: &Gstr1Return) -> Result<Vec<String>, ApiError> {
        let names = self.gstr1_voucher_names(ret)?;
        Ok(ret
            .to_check
            .iter()
            .map(|(id, why)| match names.get(id) {
                Some(name) => format!("{name}: {why}"),
                None => why.clone(),
            })
            .collect())
    }

    /// The GSTR-1 JSON for `gstin` and `period`, using the bundled rate pack.
    ///
    /// The JSON is written only when the return is complete ([`Gstr1Return::is_complete`]).
    /// Otherwise the answer is `Unsupported`, naming the vouchers that must be fixed first. From
    /// the May 2025 return period Table 12 is written as its `hsn_b2b` and `hsn_b2c` lists
    /// ([`Api::gstr1_hsn_split`]); before it, as the one combined list.
    ///
    /// # Errors
    /// As [`Api::gstr1`], and [`ApiError::Format`] when the writer refuses a value.
    pub fn gstr1_json(&self, gstin: &Gstin, period: Period) -> Result<Outcome<String>, ApiError> {
        self.gstr1_json_with_pack(gstin, period, &bundled_pack()?)
    }

    /// [`Api::gstr1_json`] with a caller-supplied rule pack.
    ///
    /// # Errors
    /// As [`Api::gstr1_json`].
    pub fn gstr1_json_with_pack(
        &self,
        gstin: &Gstin,
        period: Period,
        pack: &RulePack,
    ) -> Result<Outcome<String>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Print,
        )?;
        let ret = match self.gstr1_with_pack(gstin, period, pack)? {
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
            Outcome::Value(ret) => ret,
        };
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        if let Some(u) = incomplete(&ret, books) {
            return Ok(Outcome::Unsupported(u));
        }
        if let Some(why) = b2cs_below_zero(&ret.gstr1) {
            return Ok(Outcome::unsupported("GSTR-1 JSON", why));
        }
        // From the May 2025 return period Table 12 is written as its two tabs; before it the
        // engine says the split does not apply and the one combined table is written.
        match self.gstr1_hsn_split_with_pack(gstin, period, pack)? {
            Outcome::Value(split) => {
                if let Some(gap) = split.b2b_gaps.iter().chain(&split.b2c_gaps).next() {
                    return Ok(Outcome::unsupported(
                        "GSTR-1 JSON",
                        format!("{}: {}", voucher_name(books, gap.voucher), gap.reason),
                    ));
                }
                if let Some(why) = hsn_below_zero(&split.b2b).or_else(|| hsn_below_zero(&split.b2c))
                {
                    return Ok(Outcome::unsupported("GSTR-1 JSON", why));
                }
                Ok(Outcome::Value(
                    ledgerly_gst_formats::gstr1::gstr1_to_json_with_hsn_tabs(
                        &ret.gstr1, &split.b2b, &split.b2c,
                    )?,
                ))
            }
            Outcome::Unsupported(_) if period.from() < ledgerly_gst::gstr1::HSN_SPLIT_FROM => {
                Ok(match hsn_below_zero(&ret.gstr1.hsn) {
                    Some(why) => Outcome::unsupported("GSTR-1 JSON", why),
                    None => Outcome::Value(ledgerly_gst_formats::gstr1::gstr1_to_json(&ret.gstr1)?),
                })
            }
            // The one combined table is not the layout of these periods, so nothing is written.
            Outcome::Unsupported(u) => Ok(Outcome::Unsupported(u)),
        }
    }

    /// The GSTR-3B working for `gstin` and `period`, using the bundled rate pack. Table 4(B)(2)
    /// is the Rule 37(1) reversal of the period when the company's filing frequency is recorded.
    ///
    /// # Errors
    /// As [`Api::gstr1`].
    pub fn gstr3b(
        &self,
        gstin: &Gstin,
        period: Period,
    ) -> Result<Outcome<Gstr3bWorking>, ApiError> {
        self.gstr3b_with_pack(gstin, period, &bundled_pack()?)
    }

    /// As [`Api::gstr3b`], with `pack` as the rule pack.
    ///
    /// The working is `Unsupported` when `pack` has no usable `itc.blocked.*` entry for a purchase
    /// dated in `period` (see the module docs), and when the engine refuses a voucher.
    ///
    /// # Errors
    /// As [`Api::gstr1`].
    pub fn gstr3b_with_pack(
        &self,
        gstin: &Gstin,
        period: Period,
        pack: &RulePack,
    ) -> Result<Outcome<Gstr3bWorking>, ApiError> {
        self.guard_report(
            crate::security::ReportFacility::GstReports,
            crate::security::Action::Display,
        )?;
        self.gstr3b_worked(gstin, period, pack)
    }

    /// The GSTR-3B working for a voucher drafted from it: a level that may not see the return may
    /// still enter the voucher, which shows its own amounts only.
    pub(crate) fn gstr3b_worked(
        &self,
        gstin: &Gstin,
        period: Period,
        pack: &RulePack,
    ) -> Result<Outcome<Gstr3bWorking>, ApiError> {
        let working = match self.gstr3b_by_date(gstin, period, pack)? {
            Outcome::Value(w) => w,
            other @ Outcome::Unsupported(_) => return Ok(other),
        };
        // Corrections of earlier returns that GSTR-1 of this period carries (round s111).
        Ok(add_earlier(working, &self.earlier_returns(gstin, period)?)?)
    }

    /// The working from the vouchers of `period` alone, without the corrections of earlier
    /// returns, which change its outward supplies only.
    pub(crate) fn gstr3b_by_date(
        &self,
        gstin: &Gstin,
        period: Period,
        pack: &RulePack,
    ) -> Result<Outcome<Gstr3bWorking>, ApiError> {
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        // One registration's vouchers (round s110): the parts below read the same ones. The other
        // GSTINs' godowns are not among them, so a transfer to one is looked for here.
        let view = match books_for_return(books, gstin, period, "GSTR-3B")? {
            Outcome::Value(view) => view,
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let books = view.as_ref();
        if let Outcome::Unsupported(u) = blocked_credit_rules(books, period, pack) {
            return Ok(Outcome::Unsupported(u));
        }
        let facts = self.return_facts(gstin)?;
        Ok(build_gstr3b_with_facts(
            books, gstin, period, pack, None, &facts,
        )?)
    }
}
