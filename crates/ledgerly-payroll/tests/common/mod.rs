//! Builders shared by the payroll tests.

#![allow(
    dead_code,
    unreachable_pub,
    reason = "each test file uses part of the builders"
)]

use ledgerly_core::{Date, LedgerId, Paise, Rate, StateCode};
use ledgerly_payroll::masters::{
    Calculation, ComputeOn, EmployeeGroupId, EmployeeId, EsiDetails, Gender, IncomeType, PanEntry,
    PayHead, PayHeadType, PfDetails, Rounding, RoundingMethod, StatutoryType, TaxBasis, TaxRegime,
};
use ledgerly_payroll::masters::{Employee, Slab, SlabRevision, SlabValue};
use rust_decimal::Decimal;

pub fn rs(rupees: i64) -> Paise {
    Paise::new(rupees * 100)
}

pub fn pct(whole: i64, scale: u32) -> Rate {
    Rate(Decimal::new(whole, scale))
}

pub const BASIC: LedgerId = LedgerId(100);
pub const HRA: LedgerId = LedgerId(101);
pub const CONVEYANCE: LedgerId = LedgerId(102);
pub const OVERTIME: LedgerId = LedgerId(103);
pub const PIECE: LedgerId = LedgerId(104);
pub const BONUS: LedgerId = LedgerId(105);
pub const CANTEEN: LedgerId = LedgerId(110);
pub const PF_EE: LedgerId = LedgerId(120);
pub const ESI_EE: LedgerId = LedgerId(121);
pub const PT: LedgerId = LedgerId(122);
pub const TDS: LedgerId = LedgerId(123);
pub const NPS_EE: LedgerId = LedgerId(124);
pub const EPF_ER: LedgerId = LedgerId(130);
pub const EPS_ER: LedgerId = LedgerId(131);
pub const EDLI_ER: LedgerId = LedgerId(132);
pub const ADMIN_ER: LedgerId = LedgerId(133);
pub const ESI_ER: LedgerId = LedgerId(134);

pub fn rupee() -> Rounding {
    Rounding {
        method: RoundingMethod::Normal,
        limit: rs(1),
    }
}

pub fn no_rounding() -> Rounding {
    Rounding {
        method: RoundingMethod::NotApplicable,
        limit: rs(1),
    }
}

pub fn head(ledger: LedgerId, kind: PayHeadType, calculation: Calculation) -> PayHead {
    PayHead {
        ledger,
        kind,
        income: IncomeType::Fixed,
        affects_net: kind.net_effect().is_some(),
        gratuity: false,
        statutory: None,
        calculation,
        rounding: rupee(),
        taxable: kind.is_earning(),
        nps_salary: false,
        tax_basis: TaxBasis::default(),
        tax_component: ledgerly_payroll::masters::TaxComponent::default(),
        payslip_name: String::new(),
        registration: String::new(),
    }
}

pub fn statutory(
    ledger: LedgerId,
    kind: PayHeadType,
    ty: StatutoryType,
    compute: ComputeOn,
) -> PayHead {
    let mut h = head(ledger, kind, Calculation::Statutory { compute });
    h.statutory = Some(ty);
    h
}

pub fn basic_only() -> ComputeOn {
    ComputeOn::Formula {
        add: vec![BASIC],
        subtract: Vec::new(),
    }
}

pub fn percent_slab(from: Date, percent: Rate) -> Vec<SlabRevision> {
    vec![SlabRevision {
        from,
        slabs: vec![Slab {
            greater_than: Paise::ZERO,
            up_to: None,
            value: SlabValue::Percent(percent),
        }],
    }]
}

pub fn employee(id: u64, name: &str, joined: Date) -> Employee {
    Employee {
        id: EmployeeId(id),
        name: name.to_owned(),
        group: None,
        joined,
        number: format!("E{id:03}"),
        designation: String::new(),
        location: String::new(),
        gender: Some(Gender::Male),
        date_of_birth: None,
        blood_group: String::new(),
        address: String::new(),
        bank: None,
        pan: PanEntry::Pan("ABCPK1234F".to_owned()),
        aadhaar: String::new(),
        pf: PfDetails {
            eps_member: true,
            ..PfDetails::default()
        },
        esi: EsiDetails::default(),
        pran: String::new(),
        pt_state: StateCode::new(27).ok(),
        tax_regime: TaxRegime::Section202,
        resident: true,
        previous_employment: Vec::new(),
        tax_claims: ledgerly_payroll::tax_claims::TaxClaims::default(),
        resigned: None,
        leaving_reason: String::new(),
    }
}

pub fn in_group(mut e: Employee, group: u64) -> Employee {
    e.group = Some(EmployeeGroupId(group));
    e
}
