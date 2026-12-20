//! Why the goods of a delivery note move (round s94).
//!
//! A delivery note is issued as a delivery challan, and GSTR-1 Table 13 counts delivery challans
//! in four rows by what the goods move for. The four rows of the form (the form GSTR-1 under
//! rule 59(1) of the CGST Rules, read 2026-12-20 in a copy of the form on the gstzen.in site) are
//! "Delivery Challan for job work" (9), "for supply on approval" (10), "in case of liquid gas"
//! (11) and "in cases other than by way of supply (excluding at S no. 9 to 11)" (12). The
//! purpose is the row, so it is kept as one of these four.
//!
//! It is optional: a note stored before this round, or one nobody has said it for, has none, and
//! GSTR-1 names such a note as left out instead of guessing a row.

use serde::{Deserialize, Serialize};

/// The row of GSTR-1 Table 13 a delivery note's challan is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DeliveryPurpose {
    /// Goods sent for job work (row 9).
    JobWork,
    /// Goods sent on approval for sale or return (row 10).
    SupplyOnApproval,
    /// Liquid gas whose quantity is not known at removal (row 11).
    LiquidGas,
    /// A movement that is not by way of supply and none of the three above (row 12).
    Other,
}

impl DeliveryPurpose {
    /// The four purposes, in the order of the rows of Table 13.
    pub const ALL: [DeliveryPurpose; 4] = [
        DeliveryPurpose::JobWork,
        DeliveryPurpose::SupplyOnApproval,
        DeliveryPurpose::LiquidGas,
        DeliveryPurpose::Other,
    ];

    /// The row of Table 13 (9 to 12).
    #[must_use]
    pub const fn row(self) -> u8 {
        match self {
            DeliveryPurpose::JobWork => 9,
            DeliveryPurpose::SupplyOnApproval => 10,
            DeliveryPurpose::LiquidGas => 11,
            DeliveryPurpose::Other => 12,
        }
    }

    /// The word a command line gives for it (`job-work`, `on-approval`, `liquid-gas`, `other`).
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            DeliveryPurpose::JobWork => "job-work",
            DeliveryPurpose::SupplyOnApproval => "on-approval",
            DeliveryPurpose::LiquidGas => "liquid-gas",
            DeliveryPurpose::Other => "other",
        }
    }

    /// The purpose a command-line word names, or `None`.
    #[must_use]
    pub fn from_word(word: &str) -> Option<DeliveryPurpose> {
        let wanted = word.trim();
        DeliveryPurpose::ALL
            .into_iter()
            .find(|p| p.word().eq_ignore_ascii_case(wanted))
    }
}
