//! The company record of a new company, from what the setup screen and `ledgerly create-company` ask
//! (round s111: one place for both).

use ledgerly_core::{CompanyId, Date, Gstin, GstinError, Pan, StateCode};
use ledgerly_model::{
    Address, Company, EntityKind, Features, GstRegistration, NegativeStockPolicy,
};
use thiserror::Error;

/// What is asked of a new company.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCompany<'a> {
    /// Its name.
    pub name: &'a str,
    /// Its type.
    pub kind: EntityKind,
    /// Its city, kept as the first address line; may be blank.
    pub city: &'a str,
    /// Its GSTIN; may be blank.
    pub gstin: &'a str,
    /// Its state.
    pub state: StateCode,
    /// The financial year's first day.
    pub fy_start: Date,
    /// The day the books begin, inside that financial year.
    pub books_begin: Date,
    /// The features it uses.
    pub features: Features,
}

/// Why a new company cannot be made from what was given.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CompanyRefusal {
    /// The name is blank.
    #[error("the company needs a name")]
    NoName,
    /// The GSTIN is not one.
    #[error("the GSTIN is not valid: {0}")]
    Gstin(GstinError),
    /// The GSTIN begins with the code of another state, or of none.
    #[error("the GSTIN does not begin with the code of the company's state, {:02} {}", .0.get(), .0.name())]
    OtherState(StateCode),
    /// The PAN inside the GSTIN is not one.
    #[error("the PAN inside the GSTIN is not valid: {0}")]
    Pan(String),
}

impl NewCompany<'_> {
    /// The company record. A GSTIN must agree with the state, and is taken as a regular
    /// registration in force from the first day of the financial year.
    ///
    /// # Errors
    /// [`CompanyRefusal`].
    pub fn build(&self) -> Result<Company, CompanyRefusal> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(CompanyRefusal::NoName);
        }
        let (registrations, pan) = if self.gstin.trim().is_empty() {
            (Vec::new(), None)
        } else {
            let gstin = Gstin::parse(self.gstin).map_err(CompanyRefusal::Gstin)?;
            if gstin.state() != Some(self.state) {
                return Err(CompanyRefusal::OtherState(self.state));
            }
            let pan =
                Pan::parse(gstin.pan_str()).map_err(|e| CompanyRefusal::Pan(e.to_string()))?;
            let registration = GstRegistration {
                gstin,
                state: self.state,
                // derived: the registration is taken to apply from the first day of the year.
                effective_from: self.fy_start,
                composition: false,
                type_changes: Vec::new(),
                address: None,
            };
            (vec![registration], Some(pan))
        };
        let city = self.city.trim();
        Ok(Company {
            ineligible_itc_default: None,
            id: CompanyId(1),
            name: name.to_owned(),
            mailing_name: None,
            address: Address {
                lines: (!city.is_empty())
                    .then(|| city.to_owned())
                    .into_iter()
                    .collect(),
                pincode: None,
                state: Some(self.state),
                country: String::new(),
            },
            state: self.state,
            pan,
            registrations,
            fy_start: self.fy_start,
            books_begin: self.books_begin,
            entity_kind: self.kind,
            features: self.features,
            // Ask first: the vendor's documented behaviour (`stock_gate.rs`).
            negative_stock: NegativeStockPolicy::Warn,
            keyboard_preset: None,
        })
    }
}
