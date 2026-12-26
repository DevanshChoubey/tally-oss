//! GST engine (spec 6.3). Rule packs are effective-dated data under `packs/`; every entry has a
//! legal reference or is `pending` (and then evaluates to `Unsupported`).

pub mod advance;
pub mod advance_book;
pub mod advance_voucher;
pub mod classify;
pub mod composition;
pub mod composition_option;
pub mod compute;
pub mod einvoice_scope;
mod error;
pub mod gstr1;
pub mod gstr1_amend;
pub mod gstr1a;
pub mod gstr1a_tables;
pub mod gstr3b;
pub mod gstr3b_amend;
pub mod gstr9;
pub mod itc;
pub mod itc_adjustment;
pub mod itc_conditions;
pub mod own_supply;
pub mod own_transfers;
pub mod pack;
pub mod pos;
pub mod posted_tax;
pub mod rcm;
pub mod rcm_documents;
mod rcm_recipient;
pub mod real_estate_credit;
pub mod recon2b;
pub mod registration;
pub mod registration_type;
pub mod return_facts;
pub mod revoked_cancellation;
pub mod rule37_period;
pub mod rule37_settled;
pub mod rule42_report;
pub mod rule42_text;
pub mod setoff;
mod stray_outward;
pub mod time_of_supply;
pub mod unpaid_bills;
pub mod untaxed_supply;
mod voucher_label;

pub use error::GstError;
