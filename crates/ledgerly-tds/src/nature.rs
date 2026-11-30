//! Natures of payment and of goods, and the parties the rules turn on.

use serde::{Deserialize, Serialize};

/// A nature of payment Ledgerly deducts TDS on. Payments to residents only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TdsNature {
    /// Payments to contractors for work (1961 s.194C; 2025 s.393(1) Table Sl. 6(i)).
    Contractor,
    /// Commission or brokerage, not insurance commission (1961 s.194H; 2025 Sl. 1(ii)).
    Commission,
    /// Fees for professional services (1961 s.194J(1)(a); 2025 Sl. 6(iii)).
    ProfessionalFees,
    /// Fees for technical services, not professional services (1961 s.194J(1)(b); 2025 Sl. 6(iii)).
    TechnicalFees,
    /// Remuneration, fees or commission to a director, other than salary (1961 s.194J(1)(ba);
    /// 2025 Sl. 6(iii)).
    DirectorRemuneration,
    /// A benefit or perquisite arising from business or profession (1961 s.194R; 2025
    /// Sl. 8(iv)).
    Perquisite,
    /// Consideration for the transfer of a virtual digital asset (1961 s.194S; 2025 Sl. 8(vi)).
    VirtualDigitalAsset,
    /// A sum for the purchase of goods, by a buyer (1961 s.194Q; 2025 Sl. 8(ii)).
    PurchaseOfGoods,
    /// Interest other than interest on securities, paid by other than a bank, a co-operative
    /// bank or a post office (2025 s.393(1) Table Sl. 5(iii)).
    Interest,
}

impl TdsNature {
    /// Every supported nature, in the order lists show them.
    pub const ALL: [TdsNature; 9] = [
        TdsNature::Contractor,
        TdsNature::Commission,
        TdsNature::ProfessionalFees,
        TdsNature::TechnicalFees,
        TdsNature::DirectorRemuneration,
        TdsNature::Perquisite,
        TdsNature::VirtualDigitalAsset,
        TdsNature::PurchaseOfGoods,
        TdsNature::Interest,
    ];

    /// Stable code stored with masters and vouchers.
    pub fn code(self) -> &'static str {
        match self {
            TdsNature::Contractor => "contractor",
            TdsNature::Commission => "commission",
            TdsNature::ProfessionalFees => "professional_fees",
            TdsNature::TechnicalFees => "technical_fees",
            TdsNature::DirectorRemuneration => "director_remuneration",
            TdsNature::Perquisite => "perquisite",
            TdsNature::VirtualDigitalAsset => "virtual_digital_asset",
            TdsNature::PurchaseOfGoods => "purchase_of_goods",
            TdsNature::Interest => "interest",
        }
    }

    /// The nature for a stored code.
    pub fn from_code(code: &str) -> Option<TdsNature> {
        TdsNature::ALL.into_iter().find(|n| n.code() == code)
    }

    /// Name shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            TdsNature::Contractor => "Payments to contractors",
            TdsNature::Commission => "Commission or brokerage",
            TdsNature::ProfessionalFees => "Fees for professional services",
            TdsNature::TechnicalFees => "Fees for technical services",
            TdsNature::DirectorRemuneration => "Remuneration to a director",
            TdsNature::Perquisite => "Benefits or perquisites of business or profession",
            TdsNature::VirtualDigitalAsset => "Transfer of a virtual digital asset",
            TdsNature::PurchaseOfGoods => "Purchase of goods",
            TdsNature::Interest => "Interest other than on securities (payer not a bank)",
        }
    }
}

/// A nature of goods or of a licence Ledgerly collects TCS on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TcsNature {
    /// Alcoholic liquor for human consumption.
    Liquor,
    /// Tendu leaves.
    TenduLeaves,
    /// Timber obtained under a forest lease.
    TimberForestLease,
    /// Timber obtained by any mode other than under a forest lease.
    TimberOther,
    /// Any other forest produce (not timber or tendu leaves) obtained under a forest lease.
    OtherForestProduceLease,
    /// Scrap.
    Scrap,
    /// Minerals: coal, lignite or iron ore.
    Minerals,
    /// Licence or lease of a parking lot.
    ParkingLot,
    /// Licence or lease of a toll plaza.
    TollPlaza,
    /// Licence or lease of a mine or quarry.
    MiningQuarrying,
}

impl TcsNature {
    /// Every supported nature, in the order lists show them.
    pub const ALL: [TcsNature; 10] = [
        TcsNature::Liquor,
        TcsNature::TenduLeaves,
        TcsNature::TimberForestLease,
        TcsNature::TimberOther,
        TcsNature::OtherForestProduceLease,
        TcsNature::Scrap,
        TcsNature::Minerals,
        TcsNature::ParkingLot,
        TcsNature::TollPlaza,
        TcsNature::MiningQuarrying,
    ];

    /// Stable code stored with masters and vouchers.
    pub fn code(self) -> &'static str {
        match self {
            TcsNature::Liquor => "liquor",
            TcsNature::TenduLeaves => "tendu_leaves",
            TcsNature::TimberForestLease => "timber_forest_lease",
            TcsNature::TimberOther => "timber_other",
            TcsNature::OtherForestProduceLease => "other_forest_produce_lease",
            TcsNature::Scrap => "scrap",
            TcsNature::Minerals => "minerals",
            TcsNature::ParkingLot => "parking_lot",
            TcsNature::TollPlaza => "toll_plaza",
            TcsNature::MiningQuarrying => "mining_quarrying",
        }
    }

    /// The nature for a stored code.
    pub fn from_code(code: &str) -> Option<TcsNature> {
        TcsNature::ALL.into_iter().find(|n| n.code() == code)
    }

    /// Name shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            TcsNature::Liquor => "Alcoholic liquor for human consumption",
            TcsNature::TenduLeaves => "Tendu leaves",
            TcsNature::TimberForestLease => "Timber under a forest lease",
            TcsNature::TimberOther => "Timber by any other mode",
            TcsNature::OtherForestProduceLease => "Other forest produce under a forest lease",
            TcsNature::Scrap => "Scrap",
            TcsNature::Minerals => "Coal, lignite or iron ore",
            TcsNature::ParkingLot => "Parking lot",
            TcsNature::TollPlaza => "Toll plaza",
            TcsNature::MiningQuarrying => "Mining and quarrying",
        }
    }

    /// Whether the buyer's declaration that the goods are for manufacturing, processing or
    /// producing articles (1961 s.206C(1A); 2025 s.394(2)) takes the sale out of TCS. It
    /// covers the goods in 206C(1) / s.394(1) Table Sl. 1 to 5, not the licences.
    pub fn manufacturing_declaration_applies(self) -> bool {
        match self {
            TcsNature::Liquor
            | TcsNature::TenduLeaves
            | TcsNature::TimberForestLease
            | TcsNature::TimberOther
            | TcsNature::OtherForestProduceLease
            | TcsNature::Scrap
            | TcsNature::Minerals => true,
            TcsNature::ParkingLot | TcsNature::TollPlaza | TcsNature::MiningQuarrying => false,
        }
    }
}

/// The deductee (or buyer) kind a rate turns on. Residents only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeducteeType {
    /// An individual or a Hindu undivided family.
    IndividualHuf,
    /// A company.
    Company,
    /// A firm (including a limited liability partnership).
    Firm,
    /// Any other person (association of persons, body of individuals, trust, and so on).
    Other,
}

impl DeducteeType {
    /// Every kind, in list order.
    pub const ALL: [DeducteeType; 4] = [
        DeducteeType::IndividualHuf,
        DeducteeType::Company,
        DeducteeType::Firm,
        DeducteeType::Other,
    ];

    /// Stable code.
    pub fn code(self) -> &'static str {
        match self {
            DeducteeType::IndividualHuf => "individual_huf",
            DeducteeType::Company => "company",
            DeducteeType::Firm => "firm",
            DeducteeType::Other => "other",
        }
    }

    /// The kind for a stored code.
    pub fn from_code(code: &str) -> Option<DeducteeType> {
        DeducteeType::ALL.into_iter().find(|n| n.code() == code)
    }

    /// Name shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            DeducteeType::IndividualHuf => "Individual / HUF",
            DeducteeType::Company => "Company",
            DeducteeType::Firm => "Firm",
            DeducteeType::Other => "Other (AOP, BOI, trust and others)",
        }
    }
}

/// Whether the company is a person that must deduct for the supported natures.
///
/// The 1961 Act (ss.194C, 194H, 194J) and the 2025 Act ("designated person", s.402(11); "specified
/// person", s.402(37)) both make every person other than an individual or HUF deduct, and an
/// individual or HUF only when its turnover in the preceding year exceeded one crore rupees
/// (business) or fifty lakh rupees (profession).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeductorStatus {
    /// A company, firm or any person other than an individual or HUF.
    NotIndividualHuf,
    /// An individual or HUF whose turnover in the preceding year was above the limit.
    IndividualHufAboveLimit,
    /// An individual or HUF whose turnover in the preceding year was not above the limit.
    IndividualHufWithinLimit,
}

impl DeductorStatus {
    /// Every status, in list order.
    pub const ALL: [DeductorStatus; 3] = [
        DeductorStatus::NotIndividualHuf,
        DeductorStatus::IndividualHufAboveLimit,
        DeductorStatus::IndividualHufWithinLimit,
    ];

    /// Stable code.
    pub fn code(self) -> &'static str {
        match self {
            DeductorStatus::NotIndividualHuf => "not_individual_huf",
            DeductorStatus::IndividualHufAboveLimit => "individual_huf_above_limit",
            DeductorStatus::IndividualHufWithinLimit => "individual_huf_within_limit",
        }
    }

    /// The status for a stored code.
    pub fn from_code(code: &str) -> Option<DeductorStatus> {
        DeductorStatus::ALL.into_iter().find(|n| n.code() == code)
    }

    /// Name shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            DeductorStatus::NotIndividualHuf => "Company, firm or other (not individual/HUF)",
            DeductorStatus::IndividualHufAboveLimit => "Individual/HUF, turnover above the limit",
            DeductorStatus::IndividualHufWithinLimit => "Individual/HUF, turnover within the limit",
        }
    }

    /// Whether this deductor must deduct for the supported natures.
    pub fn must_deduct(self) -> bool {
        match self {
            DeductorStatus::NotIndividualHuf | DeductorStatus::IndividualHufAboveLimit => true,
            DeductorStatus::IndividualHufWithinLimit => false,
        }
    }
}
