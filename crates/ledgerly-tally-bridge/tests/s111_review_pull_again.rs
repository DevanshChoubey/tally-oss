//! Round s111 review: a pull again of vouchers pulled before tracking numbers were read.
//!
//! provenance: derived. Before round s111 the import dropped `TRACKINGNUMBER`, so the invoice in the books
//! has none where the same export now gives it one. Its items, quantities, amounts and tax are what
//! they were, so nothing that rests on those may be lost or refused for it.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and index"
)]

#[path = "../../ledgerly-engine/tests/s26_fixture/mod.rs"]
mod s26_fixture;

use std::collections::{BTreeMap, BTreeSet};

use ledgerly_core::{Date, Decimal, GodownId, Qty, SignedAmount, StockItemId, TallyRef, UnitId};
use ledgerly_model::{
    Books, Godown, GodownAllocation, InventoryLine, LineRefs, StockItem, StoredGst, Unit, UnitKind,
    ValuationMethod, Voucher, VoucherMode,
};
use ledgerly_store::Event;
use ledgerly_tally_bridge::repull::{Rebased, rebase};
use s26_fixture::{
    DEBTOR, SALES, T_SALES, books_with_usd, fx, line, on_line, paise, rate, voucher, with_voucher,
};
use time::macros::date;

const PEN: StockItemId = StockItemId(1);
const NOS: UnitId = UnitId(1);
const MAIN: GodownId = GodownId(1);

fn books() -> Books {
    let mut b = books_with_usd(Vec::new());
    b.masters.units.insert(
        NOS,
        Unit {
            id: NOS,
            symbol: "Nos".to_owned(),
            formal_name: "Numbers".to_owned(),
            decimals: 0,
            kind: UnitKind::Simple,
            uqc: None,
            tally: None,
        },
    );
    b.masters.godowns.insert(
        MAIN,
        Godown {
            id: MAIN,
            name: "Main Location".to_owned(),
            parent: None,
            tally: None,
            gst_place: None,
        },
    );
    b.masters.stock_items.insert(
        PEN,
        StockItem {
            id: PEN,
            name: "Pen".to_owned(),
            aliases: Vec::new(),
            group: None,
            unit: NOS,
            alt_unit: None,
            hsn: None,
            gst_history: Vec::new(),
            valuation: ValuationMethod::AverageCost,
            batches_enabled: false,
            track_mfg_date: false,
            use_expiry_dates: false,
            opening: Vec::new(),
            standard_costs: Vec::new(),
            ineligible_itc: None,
            reverse_charge: false,
            prices: Vec::new(),
            standard_prices: Vec::new(),
            boms: Vec::new(),
            tally: None,
        },
    );
    b
}

/// 10 Pens at 60.00 = 600.00 sold on 2 May 2026, under `tracking`.
fn sale(rupees: i64, tracking: Option<&str>) -> Voucher {
    let amount = paise(rupees * 100);
    let ten = Qty(Decimal::from(10));
    let mut v = voucher(
        1,
        T_SALES,
        date!(2026 - 05 - 02),
        vec![
            line(DEBTOR, SignedAmount::dr(amount), Vec::new()),
            line(SALES, SignedAmount::cr(amount), Vec::new()),
        ],
    );
    v.mode = VoucherMode::ItemInvoice;
    v.party = Some(DEBTOR);
    v.inventory_lines = vec![InventoryLine {
        item: PEN,
        qty: ten,
        unit: NOS,
        rate: rate(&(rupees / 10).to_string()),
        discount_percent: None,
        amount,
        ledger: Some(SALES),
        godowns: vec![GodownAllocation {
            godown: MAIN,
            batch: None,
            qty: ten,
            amount,
        }],
        refs: LineRefs {
            tracking: tracking.map(str::to_owned),
            ..LineRefs::default()
        },
    }]
    .into();
    v.tally = Some(Box::new(TallyRef {
        guid: "g-1".to_owned(),
        alter_id: None,
    }));
    v
}

fn again(held: Voucher, fresh: Voucher, lock: Option<Date>) -> Result<Rebased, String> {
    rebase(
        vec![Event::VoucherPosted(fresh)],
        &BTreeSet::new(),
        &BTreeMap::new(),
        &with_voucher(books(), held),
        lock,
    )
    .map_err(|u| u.reason)
}

fn altered(out: &Rebased) -> Option<&Voucher> {
    out.events.iter().find_map(|e| {
        if let Event::VoucherAltered { after, .. } = e {
            Some(after)
        } else {
            None
        }
    })
}

#[test]
fn a_tracking_number_is_taken_and_the_stored_gst_stays() {
    let mut held = sale(600, None);
    held.gst = Some(Box::new(StoredGst {
        pack_version: "test".to_owned(),
        lines: Vec::new(),
        round_off: paise(0),
    }));
    let out = again(held.clone(), sale(600, Some("DN1")), None).unwrap();
    let after = altered(&out).unwrap();
    assert_eq!(
        after.inventory_lines[0].refs.tracking.as_deref(),
        Some("DN1")
    );
    assert_eq!(after.gst, held.gst);
}

#[test]
fn a_tracking_number_does_not_refuse_an_invoice_with_dollar_amounts() {
    let mut held = sale(600, None);
    held.rare.forex = vec![on_line(0, fx("10", "60"))].into();
    let out = again(held.clone(), sale(600, Some("DN1")), None).unwrap();
    assert_eq!(altered(&out).unwrap().rare.forex, held.rare.forex);
}

#[test]
fn in_a_locked_period_the_invoice_is_kept_and_named_and_the_pull_goes_on() {
    let out = again(
        sale(600, None),
        sale(600, Some("DN1")),
        Some(date!(2026 - 05 - 31)),
    )
    .unwrap();
    assert_eq!(altered(&out), None);
    assert!(
        out.warnings
            .iter()
            .any(|w| w.message.contains("locked") && w.message.contains("stock still moves here"))
    );
}

#[test]
fn an_address_of_delivery_stays_when_the_amount_changes() {
    let mut held = sale(600, None);
    held.rare
        .extra
        .insert("gst.delivery.address".to_owned(), "4 Dock Road".to_owned());
    held.rare
        .extra
        .insert("gst.delivery.state".to_owned(), "27".to_owned());
    let out = again(held, sale(700, None), None).unwrap();
    let after = altered(&out).unwrap();
    assert!(after.rare.extra.contains_key("gst.delivery.address"));
}
