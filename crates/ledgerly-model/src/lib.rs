//! Masters, vouchers and the [`Books`] read model.
//!
//! Plain data with serde. Domain logic elsewhere is written as pure functions over [`Books`]
//! (plan: "Architecture"). Store-free invariant checks live in [`validate`].

pub mod billed;
mod books;
pub mod cash_buyer;
mod company;
mod credit_terms;
mod currency;
pub mod delivery_purpose;
pub mod ecommerce;
mod error;
mod godown_place;
mod group;
mod interest;
mod inventory;
mod ledger;
pub mod line_rare;
mod masters;
mod msme;
mod names;
mod opening_bills;
pub mod party_registration;
mod records;
mod voucher;
mod voucher_class;
pub mod voucher_rare;
pub mod voucher_registration;
mod voucher_type;

pub mod country;
pub mod edoc;
pub mod extra_fields;
pub mod features;
pub mod gst_type;
pub mod port;
pub mod registration_address;
pub mod registration_history;
pub mod seed_godowns;
pub mod seed_groups;
pub mod seed_ledgers;
pub mod seed_voucher_types;
pub mod shared_rows;
pub mod shelf_life;
pub mod thin_vec;
pub mod validate;

pub use books::{Books, Posting, Scenario, StockMove};
pub use company::{
    Address, Company, EntityKind, Features, Flag, GstRegistration, NegativeStockPolicy,
};
pub use credit_terms::CreditTerms;
pub use currency::{
    Currency, ForexAmount, ForexTarget, LedgerCurrency, LineForex, RateOfExchange, base_value,
};
pub use delivery_purpose::DeliveryPurpose;
pub use ecommerce::{EcommerceSection, EcommerceSupply};
pub use error::VoucherError;
pub use extra_fields::ExtraFields;
pub use godown_place::GodownPlace;
pub use group::{Group, Nature, ReservedGroup};
pub use gst_type::{GstTypeChange, TypeOver};
pub use interest::{
    InterestBalances, InterestBasis, InterestRate, InterestRounding, InterestRoundingMethod,
    InterestStyle, InterestTerms, RateStart,
};
pub use inventory::{
    AltUnit, Batch, Bom, BomLine, BomLineKind, CostCategory, CostCentre, Godown, GstHistory,
    OpeningStock, PriceList, PriceSlab, StandardCost, StockGroup, StockItem, Unit, UnitKind,
    ValuationMethod,
};
pub use ledger::{
    BankDetails, BillWiseConfig, ClosingValue, GstClassification, Ledger, NatureOfTransaction,
    PartyDetails, RegistrationType, ReservedLedger, TaxDetails, TaxLedgerKind, Taxability,
};
pub use line_rare::{ItcMarkReason, LineRare, LineRareFields};
pub use masters::{MasterSnapshot, Masters};
pub use msme::{BankRate, BankRates, EnterpriseClass, MsmeFact, MsmeHistory};
pub use opening_bills::{OpeningBill, OpeningBills};
pub use records::{AiActivity, AiActivityKind, AiFeature, BankMatch, MatchKind, ProposalRecord};
pub use registration_address::{AddressMissing, is_first_registration, registration_address};
pub use registration_history::RegistrationCancellation;
pub use thin_vec::ThinVec;
pub use voucher::{
    AdditionalCost, BankAllocation, BillAllocation, BillRefKind, CostAllocation, GodownAllocation,
    GstLine, InstrumentKind, InventoryLine, JournalSide, LedgerLine, LineRefs, Preclose, StoredGst,
    Voucher, VoucherMode, VoucherStatus,
};
pub use voucher_class::{VoucherClass, VoucherClasses};
pub use voucher_rare::{RareFields, VoucherRare};
pub use voucher_registration::{
    RegistrationError, numbered_per_registration, registration_for, registrations_for,
};
pub use voucher_type::{
    BaseVoucherKind, NumberingConfig, NumberingMethod, Renumbering, RestartPeriod, VoucherType,
};
