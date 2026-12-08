//! Round s32: holding a voucher's parts behind a pointer, or in a list that takes a pointer's room
//! when empty, must not change a single byte of the stored form. A record hash is SHA-256 over the
//! canonical CBOR of `(seq, prev_hash, meta, event)` (`ledgerly_store::commit` module doc), so an
//! unchanged hash for a posted voucher means unchanged bytes.
//!
//! Provenance: `observed`. `AT_2338059A_*` are the record hashes of the two events below, printed
//! by this test when it was first run on the tree of commit 2338059a (before round s32 held the
//! GST record, the imported identity and the bank details behind a pointer), on 2026-12-06. They
//! are not produced by the new code. The voucher literals are written so they build against both
//! layouts (`.map(Into::into)`, `.into()`).
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]
#![allow(
    clippy::unnecessary_map_on_constructor,
    reason = "`Some(x).map(Into::into)` builds both the in-line and the boxed layout, so this file \
              ran unchanged on the tree of 2338059a"
)]

use std::collections::BTreeMap;

use ledgerly_core::{
    CostCategoryId, CostCentreId, CurrencyId, Date, Decimal, EventSeq, LedgerId, Month,
    OffsetDateTime, Paise, Rate, SignedAmount, StateCode, TallyRef, UserId, VoucherId,
    VoucherTypeId,
};
use ledgerly_model::{
    BankAllocation, BillAllocation, BillRefKind, CostAllocation, ForexAmount, ForexTarget, GstLine,
    InstrumentKind, LedgerLine, LineForex, StoredGst, TaxLedgerKind, Voucher, VoucherMode,
    VoucherStatus,
};
use ledgerly_store::commit::record_hash;
use ledgerly_store::{Actor, AuditMeta, Event};

fn date(d: u8) -> Date {
    Date::from_calendar_date(2026, Month::November, d).unwrap()
}

fn meta() -> AuditMeta {
    AuditMeta {
        actor: Actor::User(UserId(1)),
        at: OffsetDateTime::UNIX_EPOCH,
        reason: None,
        app_version: "0.0.0-test".to_owned(),
    }
}

fn line(ledger: u64, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        ledger: LedgerId(ledger),
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        bank: None,
        ineligible_itc: None,
    }
}

/// A voucher with every part that round s32 holds apart left empty.
fn plain() -> Voucher {
    Voucher {
        id: VoucherId(1),
        type_id: VoucherTypeId(5),
        number: Some("PY/1".to_owned().into()),
        series: None,
        date: date(12),
        supply_date: None,
        payment_date: None,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: "City Power".to_owned().into(),
        ledger_lines: vec![
            line(2, SignedAmount::dr(Paise::new(1_486_000))),
            line(1, SignedAmount::cr(Paise::new(1_486_000))),
        ],
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: BTreeMap::new().into(),
        price_level: None,
        additional_costs: Vec::new().into(),
        forex: Vec::new().into(),
    }
}

/// The same voucher with every one of those parts present.
fn full() -> Voucher {
    let mut v = plain();
    v.id = VoucherId(2);
    let mut party = line(3, SignedAmount::dr(Paise::new(1_486_000)));
    party.bills = vec![BillAllocation {
        kind: BillRefKind::Against,
        name: "INV-7".to_owned(),
        due_date: Some(date(30)),
        credit_days: Some(18),
        amount: SignedAmount::dr(Paise::new(1_486_000)),
    }]
    .into();
    party.cost = vec![CostAllocation {
        category: CostCategoryId(1),
        centre: CostCentreId(4),
        amount: Paise::new(1_486_000),
    }]
    .into();
    let mut bank = line(1, SignedAmount::cr(Paise::new(1_486_000)));
    bank.bank = Some(BankAllocation {
        instrument: InstrumentKind::Neft,
        instrument_number: Some("N123".to_owned()),
        instrument_date: Some(date(12)),
        bank_date: Some(date(13)),
        favouring: None,
    })
    .map(Into::into);
    v.ledger_lines = vec![party, bank];
    v.place_of_supply = Some(StateCode::new(29).unwrap());
    v.gst = Some(StoredGst {
        pack_version: "test".to_owned(),
        lines: vec![GstLine {
            ledger: LedgerId(9),
            kind: TaxLedgerKind::Igst,
            taxable: Paise::new(1_000_000),
            rate_percent: Rate(Decimal::new(18, 0)),
            tax: Paise::new(180_000),
        }],
        round_off: Paise::new(0),
    })
    .map(Into::into);
    v.tally = Some(TallyRef {
        guid: "guid-1".to_owned(),
        alter_id: Some(7),
    })
    .map(Into::into);
    v.forex = vec![LineForex {
        target: ForexTarget::Line(0),
        amount: ForexAmount {
            currency: CurrencyId(2),
            amount: Decimal::new(17_500, 2),
            rate: Rate(Decimal::new(8_491, 2)),
        },
    }]
    .into();
    v
}

fn hex(bytes: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

const AT_2338059A_PLAIN: &str = "19c19cdd9150b39d73735a42b929c289627a354ee3793179817f87f7497fb1f9";
const AT_2338059A_FULL: &str = "3b6be108f8fffd5cbfd245864b7d73bfb7d4276fb9a8367c079c5b883497e53b";

#[test]
fn a_posted_voucher_keeps_its_record_hash_from_before_round_s32() {
    let prev = [0u8; 32];
    let a = record_hash(EventSeq(1), &prev, &meta(), &Event::VoucherPosted(plain())).unwrap();
    let b = record_hash(EventSeq(2), &a, &meta(), &Event::VoucherPosted(full())).unwrap();
    assert_eq!(hex(&a), AT_2338059A_PLAIN);
    assert_eq!(hex(&b), AT_2338059A_FULL);
}
