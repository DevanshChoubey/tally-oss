//! The cancellations of a GST registration, with the orders that revoked them (s166).
//!
//! CGST Act s.16(6) extends the time limit of input tax credit by the dates of these orders, so
//! they are recorded as facts of a GSTIN. They are kept apart from
//! [`GstRegistration`](crate::GstRegistration), and a company file with none recorded reads as an
//! empty list. The type of the registration (regular or composition) is not part of this.

use ledgerly_core::Date;
use serde::{Deserialize, Serialize};

/// One cancellation of a GST registration under CGST Act s.29.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RegistrationCancellation {
    /// The date of the order of cancellation.
    pub ordered_on: Date,
    /// The day the cancellation takes effect. The order may set a day before its own date.
    pub effective_from: Date,
    /// The date of the order that revoked the cancellation, under s.30 or on an order of the
    /// Appellate Authority, the Appellate Tribunal or a court. `None` while it stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoked_on: Option<Date>,
}

/// The first fault in the dates of `history`, or `None`. A revocation is not dated before the
/// order it revokes or before the cancellation takes effect; the cancellations are in date order;
/// and a registration is cancelled again only after the earlier cancellation was revoked.
#[must_use]
pub fn cancellation_fault(history: &[RegistrationCancellation]) -> Option<String> {
    let mut earlier: Option<&RegistrationCancellation> = None;
    for c in history {
        if let Some(revoked) = c.revoked_on {
            if revoked < c.ordered_on {
                return Some(format!(
                    "the cancellation ordered on {} is revoked on {revoked}, before it",
                    c.ordered_on
                ));
            }
            if revoked < c.effective_from {
                return Some(format!(
                    "the cancellation ordered on {} takes effect on {}, after it is revoked on \
                     {revoked}",
                    c.ordered_on, c.effective_from
                ));
            }
        }
        if let Some(e) = earlier {
            match e.revoked_on {
                None => {
                    return Some(format!(
                        "the cancellation ordered on {} is not revoked, so the registration \
                         cannot be cancelled again on {}",
                        e.ordered_on, c.ordered_on
                    ));
                }
                Some(revoked) if revoked > c.ordered_on => {
                    return Some(format!(
                        "the registration is cancelled on {} while the cancellation ordered on {} \
                         stands until {revoked}",
                        c.ordered_on, e.ordered_on
                    ));
                }
                Some(_) => {}
            }
        }
        earlier = Some(c);
    }
    None
}
