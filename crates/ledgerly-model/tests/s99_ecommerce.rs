//! Round s99: a sale names the e-commerce operator it went through and the section that decides
//! who pays the tax; a party ledger can be marked as an operator. Both are stored only when set,
//! and a record stored before this round reads back with none.
//!
//! provenance: derived. The two sections are CGST Act section 52 (the operator collects tax at
//! source) and section 9(5) (the operator pays the tax), the two rows (a) and (b) of GSTR-1 Table
//! 14 (notification 26/2022-Central Tax, read 2026-12-20).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_core::{LedgerId, VoucherId, VoucherTypeId};
use ledgerly_model::{
    EcommerceSection, EcommerceSupply, Voucher, VoucherMode, VoucherRare, VoucherStatus,
};
use time::macros::date;

fn sale() -> Voucher {
    Voucher {
        id: VoucherId(1),
        type_id: VoucherTypeId(1),
        number: Some("S/0001".to_owned().into()),
        rare: VoucherRare::new(),
        date: date!(2026 - 10 - 05),
        status: VoucherStatus::Regular,
        mode: VoucherMode::ItemInvoice,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: Vec::new().into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

#[test]
fn the_sections_are_numbered_as_the_act_numbers_them() {
    let numbers: Vec<&str> = EcommerceSection::ALL.iter().map(|s| s.number()).collect();
    assert_eq!(numbers, ["52", "9(5)"]);
}

#[test]
fn a_command_line_word_names_each_section() {
    for section in EcommerceSection::ALL {
        assert_eq!(EcommerceSection::from_word(section.word()), Some(section));
    }
    assert_eq!(EcommerceSection::from_word("9(5)"), None);
}

#[test]
fn a_sale_without_an_operator_stores_no_operator_field() {
    let json = serde_json::to_value(sale()).unwrap();
    assert_eq!(json.get("ecommerce"), None);
}

#[test]
fn an_operator_and_section_are_stored_and_read_back() {
    for section in EcommerceSection::ALL {
        let mut v = sale();
        v.rare.ecommerce = Some(EcommerceSupply {
            operator: LedgerId(7),
            section,
        });
        let text = serde_json::to_string(&v).unwrap();
        let back: Voucher = serde_json::from_str(&text).unwrap();
        assert_eq!(back.rare.ecommerce, v.rare.ecommerce);
        assert_eq!(back, v);
    }
}

// An old file has no such field: the voucher reads with none, and is the same voucher.
#[test]
fn a_voucher_stored_before_the_field_existed_reads_with_none() {
    let mut v = sale();
    v.rare.ecommerce = Some(EcommerceSupply {
        operator: LedgerId(7),
        section: EcommerceSection::Pays95,
    });
    let mut json = serde_json::to_value(&v).unwrap();
    json.as_object_mut().unwrap().remove("ecommerce");
    let old: Voucher = serde_json::from_value(json).unwrap();
    assert_eq!(old.rare.ecommerce, None);
    assert_eq!(old, sale());
}
