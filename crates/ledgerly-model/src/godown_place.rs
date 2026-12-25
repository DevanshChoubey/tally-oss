//! Which registration the stock in a godown is under (round s111).
//!
//! CGST Act s.25(4) treats each registration of one person as a distinct person, and s.25(5) does
//! the same for an establishment in a State against the registered ones elsewhere
//! (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>, read 2026-12-25). Two GSTINs may
//! be in one State (s.25(2)), so it is the GSTIN that tells two godowns apart, and a State is
//! recorded only where the company holds none.

use ledgerly_core::{Gstin, StateCode};
use serde::{Deserialize, Serialize};

/// Whose stock a godown holds, for GST. A godown that records none of these says nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GodownPlace {
    /// A place of business of this GSTIN of the company.
    Registration(Gstin),
    /// The company's own place in a State where it holds no GSTIN.
    Unregistered(StateCode),
    /// The place of someone else, such as a job worker (CGST Act s.143) or a consignee, holding
    /// the company's goods or goods the company holds for them.
    ThirdParty,
}
