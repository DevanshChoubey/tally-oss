//! Round s64: a voucher's unknown imported fields (rule A9) are held behind one pointer, null
//! while there are none. That must not change a byte of the stored form: the fields are still
//! written as a map, `{}` when there are none, and a stored `{}` reads back as no fields at all.
//! A record hash is SHA-256 over the canonical CBOR of `(seq, prev_hash, meta, event)`
//! (`ledgerly_store::commit` module doc), so an unchanged hash means unchanged bytes.
//!
//! Provenance: `observed`. `AT_99363862_*` are the record hashes of the two events below, printed
//! by this test when it was first run on the tree of commit 99363862 (before round s64 moved the
//! fields behind a pointer), on 2026-12-08. They are not produced by the new code. The voucher
//! literals build against both layouts (`collect()`, `Default::default()`, `.into()`).
#![allow(
    clippy::unwrap_used,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]
#![allow(
    clippy::unnecessary_map_on_constructor,
    clippy::useless_conversion,
    clippy::default_trait_access,
    reason = "the literals build against the layouts before and after round s64 (and against the \
              number and the lines held in a smaller form later), so this file ran unchanged on \
              the tree of 99363862"
)]

use ledgerly_core::{
    Date, EventSeq, LedgerId, Month, OffsetDateTime, Paise, SignedAmount, UserId, VoucherId,
    VoucherTypeId,
};
use ledgerly_model::{LedgerLine, Voucher, VoucherMode, VoucherStatus};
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

/// A two-line payment with no unknown fields.
fn plain() -> Voucher {
    Voucher {
        id: VoucherId(1),
        type_id: VoucherTypeId(5),
        number: Some("PY/1".to_owned()).map(Into::into),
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
        ]
        .into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
        extra: Default::default(),
        price_level: None,
        additional_costs: Vec::new().into(),
        forex: Vec::new().into(),
    }
}

/// The same voucher carrying two fields of an imported file that the books do not know.
fn with_extra() -> Voucher {
    let mut v = plain();
    v.id = VoucherId(2);
    v.extra = [
        (
            "PERSISTEDVIEW".to_owned(),
            "Accounting Voucher View".to_owned(),
        ),
        ("VCHENTRYMODE".to_owned(), "As Voucher".to_owned()),
    ]
    .into_iter()
    .collect();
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

const AT_99363862_PLAIN: &str = "19c19cdd9150b39d73735a42b929c289627a354ee3793179817f87f7497fb1f9";
const AT_99363862_EXTRA: &str = "97c8221ee5af76c30d7fc1c001cd1c631d9da6f9191f5b64f6c54b1316fd663d";

#[test]
fn a_voucher_keeps_its_record_hash_with_and_without_unknown_fields() {
    let prev = [0u8; 32];
    let a = record_hash(EventSeq(1), &prev, &meta(), &Event::VoucherPosted(plain())).unwrap();
    let b = record_hash(
        EventSeq(2),
        &a,
        &meta(),
        &Event::VoucherPosted(with_extra()),
    )
    .unwrap();
    assert_eq!(hex(&a), AT_99363862_PLAIN);
    assert_eq!(hex(&b), AT_99363862_EXTRA);
}

#[test]
fn a_stored_voucher_reads_back_unchanged_with_and_without_unknown_fields() {
    for v in [plain(), with_extra()] {
        let mut bytes = Vec::new();
        ciborium::into_writer(&v, &mut bytes).unwrap();
        let back: Voucher = ciborium::from_reader(bytes.as_slice()).unwrap();
        assert_eq!(back, v);
        assert_eq!(back.extra.len(), v.extra.len());
    }
}
