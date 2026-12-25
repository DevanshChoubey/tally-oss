//! TDS and TCS for Ledgerly.
//!
//! * [`regime`]: which Income-tax Act governs a date (the 1961 Act until 31 March 2026, the
//!   Income-tax Act 2025 from 1 April 2026).
//! * [`nature`]: the natures of payment (TDS) and natures of goods (TCS) Ledgerly supports, and
//!   the deductee and deductor kinds the rules turn on.
//! * [`pack`]: effective-dated rule versions with the section, rates, thresholds and the no-PAN
//!   rate, each citing its source.
//! * [`deduct`] and [`collect`]: the deduction (TDS) and collection (TCS) on one voucher.
//! * [`non_resident`]: the deduction on a sum paid to a non-resident (1961 s.195; 2025
//!   s.393(2) Table Sl. 17).
//! * [`due`]: the date the deducted or collected tax is due for deposit.
//! * [`interest`]: the interest on tax deposited after it.
//! * [`statement`]: the quarterly statement as the text file the validation utility reads.
//!
//! Every function answers with a value, [`Outcome::Unsupported`](ledgerly_core::Outcome) or a
//! typed [`TdsError`]; nothing here guesses a figure.

pub mod collect;
pub mod deduct;
pub mod due;
mod error;
pub mod interest;
pub mod nature;
pub mod non_resident;
pub mod pack;
pub mod regime;
pub mod statement;

pub use collect::{
    ReceiptTcsInput, TcsAbroad, TcsAbroadInput, TcsInput, TcsStatus, TcsWorking, collect_tcs,
    collect_tcs_abroad, collect_tcs_on_receipt,
};
pub use deduct::{
    AdvanceCover, CatchUp, DeductionStatus, EarlierCredit, LowerCertificate, OpenAdvance, PaidBack,
    RateBasis, TdsInput, TdsWorking, deduct_tds, deduct_tds_on_goods, transporter_working,
};
pub use due::{DeductorOffice, deposit_due_date, government_deposit_due_date};
pub use error::TdsError;
pub use interest::{LateInterest, late_payment_interest};
pub use nature::{DeducteeType, DeductorStatus, PayeeAge, TcsNature, TdsNature};
pub use non_resident::{
    NonResidentAnswers, NonResidentIncome, NonResidentInput, NonResidentWorking, SurchargeBand,
    deduct_non_resident,
};
pub use pack::{
    BankInterest, PayerRule, TaxBase, TcsRule, TdsRule, WithinLimit, tcs_rule, tcs_rules, tds_rule,
    tds_rules,
};
pub use regime::{
    ACT_2025_START, FY_2024_25_START, LATER_BILLS, Regime, SUPPORTED_FROM, TCS_BY_HAND,
    TDS_BY_HAND, regime_for,
};
