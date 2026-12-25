//! The address of each GSTIN of the company after the first (round s111): entering it, and the
//! seller's or consigner's block of an e-invoice or e-way bill made from it. The law is cited in
//! [`ledgerly_model::registration_address`](mod@ledgerly_model::registration_address).

use ledgerly_core::{Gstin, Outcome, StateCode};
use ledgerly_gst_formats::einvoice::EInvParty;
use ledgerly_model::{
    Address, Books, Company, GstRegistration, is_first_registration, registration_address,
};

use crate::einvoice::party_block;
use crate::error::ApiError;
use crate::facade::Api;

const WHAT: &str = "The address of a GSTIN";

/// The company as the seller or consigner under its registration `own`, with that registration's
/// address, State code and PIN code (FORM GST INV-1 items 4.1 to 4.8; FORM GST EWB-01 note 5).
///
/// # Errors
/// What the address lacks, naming the GSTIN and where it is entered when it is not the first.
pub(crate) fn own_block(books: &Books, own: &GstRegistration) -> Result<EInvParty, String> {
    let company = &books.company;
    let name = company
        .mailing_name
        .clone()
        .unwrap_or_else(|| company.name.clone());
    let address = registration_address(company, own).map_err(|e| e.to_string())?;
    let block = |who: &str| party_block(who, name, Some(own.gstin.clone()), own.state, address);
    if is_first_registration(company, own) {
        return block("the company");
    }
    block(&format!("GSTIN {}", own.gstin))
        .map_err(|why| format!("{why}; complete its address on the screen GSTINs of the company"))
}

/// `typed` as it is kept with a registration of `state`: its lines and PIN code without blanks around them;
/// `None` when nothing is typed.
pub(crate) fn kept(typed: &Address, state: StateCode) -> Option<Address> {
    let clean = |text: &str| Some(text.trim().to_owned()).filter(|t| !t.is_empty());
    let lines: Vec<String> = typed.lines.iter().filter_map(|l| clean(l)).collect();
    let pincode = typed.pincode.as_deref().and_then(clean);
    if lines.is_empty() && pincode.is_none() {
        return None;
    }
    Some(Address {
        lines,
        pincode,
        // The forms write the State code of the GSTIN beside it.
        state: Some(state),
        country: String::new(),
    })
}

/// Why the addresses of the registrations of `company` cannot be kept, or `None`. Whether an
/// address is enough for an e-invoice is said when one is made; here it needs a line, and a PIN
/// code of six digits when one is given.
pub(crate) fn address_refusal(company: &Company) -> Option<String> {
    let (first, further) = company.registrations.split_first()?;
    if first.address.is_some() {
        return Some(format!(
            "{} is the company's first GSTIN and its address is the company's own; change it in \
             the company details",
            first.gstin
        ));
    }
    further.iter().find_map(|r| {
        let address = r.address.as_ref()?;
        let six = |p: &String| {
            p.len() == 6 && !p.starts_with('0') && p.bytes().all(|b| b.is_ascii_digit())
        };
        if address.lines.iter().all(|l| l.trim().is_empty()) {
            Some(format!("the address of {} has no line", r.gstin))
        } else if !address.pincode.as_ref().is_none_or(six) {
            Some(format!(
                "the PIN code of the address of {} is not one: it has six digits and does not \
                 start with 0",
                r.gstin
            ))
        } else if address.state != Some(r.state) {
            Some(format!(
                "the address of {} is not in {}, the State of the GSTIN",
                r.gstin,
                r.state.name()
            ))
        } else {
            None
        }
    })
}

impl Api {
    /// Keeps `address`, that of the principal place of business, with the company's further GSTIN
    /// `gstin`, as one audited change; a blank one takes away what was kept. Its State is the
    /// GSTIN's. `Unsupported`, in words, for the company's first GSTIN, whose address is the
    /// company's own, for a GSTIN the company does not hold, and for an address with a PIN code
    /// that is not one or with no line.
    ///
    /// # Errors
    /// As [`Api::alter_company`].
    pub fn set_registration_address(
        &mut self,
        gstin: &Gstin,
        address: &Address,
    ) -> Result<Outcome<()>, ApiError> {
        let mut company = match self.cached_books()? {
            Outcome::Value(books) => books.company.clone(),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let Some(own) = company.registrations.iter_mut().find(|r| r.gstin == *gstin) else {
            return Ok(Outcome::unsupported(
                WHAT,
                format!("{gstin} is not a registration of the company"),
            ));
        };
        own.address = kept(address, own.state);
        if let Some(why) = address_refusal(&company) {
            return Ok(Outcome::unsupported(WHAT, why));
        }
        self.alter_company(&company)
    }
}
