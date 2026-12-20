//! A sale made through an e-commerce operator (round s99).
//!
//! The operator is a party ledger marked as one, with its GSTIN as an operator (the registration
//! it collects tax at source under, `PartyDetails::ecommerce_operator`). The seller's voucher
//! names that ledger and says which of two provisions applies, because the books cannot tell:
//!
//! * CGST Act section 52: the operator collects tax at source and the seller pays the GST. The
//!   sale stays in its own tables of GSTR-1 and in GSTR-3B table 3.1(a), and GSTR-1 table 14(a)
//!   summarises it by operator.
//! * CGST Act section 9(5): the operator pays the GST, not the seller. GSTR-1 table 14(b) holds
//!   it, GSTR-3B table 3.1.1(ii) shows it, and it is in neither Table 4A, 4B nor 3.1(a).
//!
//! Sources, read 2026-12-20: GSTN advisory on the new tables 14 and 15 of GSTR-1
//! (<https://tutorial.gst.gov.in/downloads/news/updated_advisory_new_table1415_cr23892_sj_10.01.2024.pdf>),
//! notification 26/2022-Central Tax with the table-specific instructions
//! (<https://gstcouncil.gov.in/sites/default/files/2024-05/ct26-2022.pdf>), and GSTN advisory on
//! GSTR-3B table 3.1.1
//! (<https://tutorial.gst.gov.in/downloads/news/gstr_3b_sec_9_5_advisory_19_07_22.pdf>).
//!
//! The choice between the two is the user's. A voucher is never given section 9(5) from its
//! description, and one with neither stays a plain sale.

use ledgerly_core::LedgerId;
use serde::{Deserialize, Serialize};

/// Which provision makes the operator liable for the tax on a sale through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EcommerceSection {
    /// Section 52: the operator collects tax at source; the seller pays the GST.
    Collects52,
    /// Section 9(5): the operator pays the GST on the sale.
    Pays95,
}

impl EcommerceSection {
    /// The two sections, in the order GSTR-1 table 14 lists them.
    pub const ALL: [EcommerceSection; 2] = [EcommerceSection::Collects52, EcommerceSection::Pays95];

    /// The section number as the Act writes it, `52` or `9(5)`.
    #[must_use]
    pub const fn number(self) -> &'static str {
        match self {
            EcommerceSection::Collects52 => "52",
            EcommerceSection::Pays95 => "9(5)",
        }
    }

    /// The word a command line gives for it (`52`, `9-5`).
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            EcommerceSection::Collects52 => "52",
            EcommerceSection::Pays95 => "9-5",
        }
    }

    /// The section a command-line word names, or `None`.
    #[must_use]
    pub fn from_word(word: &str) -> Option<EcommerceSection> {
        EcommerceSection::ALL
            .into_iter()
            .find(|s| s.word().eq_ignore_ascii_case(word.trim()))
    }
}

/// The e-commerce operator a sale went through, and the section that decides who pays the tax.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EcommerceSupply {
    /// The operator's party ledger, which must carry `PartyDetails::ecommerce_operator`.
    pub operator: LedgerId,
    /// Section 52 or section 9(5).
    pub section: EcommerceSection,
}
