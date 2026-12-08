//! Round s53: the balance after saving, for a voucher open for alteration, counts the altered
//! voucher once.
//!
//! Found in the app capture `contra.alter-forex` (round s52): the forex sample's contra of
//! 12 Nov 2026 (Dollar Account Dr $500 at 82 = 41,000.00, from Saptagiri Commercial Bank A/c),
//! typed again as $500 at 83 = 41,500.00, showed "Saptagiri Commercial Bank A/c after 5,67,640.00":
//! the stored 41,000.00 and the new 41,500.00 both taken off.
//!
//! Provenance: `derived` by hand from the seed (`assets/godavari.toml`) and `src/forex.rs`.
//! Saptagiri's opening 8,41,274.50 Dr; receipts RC/0208 to RC/0214 (30 Apr to 31 Oct) 10,20,000.00 +
//! 11,45,000.00 + 9,80,000.00 + 12,10,000.00 + 12,16,580.00 + 10,23,750.00 + 14,66,779.50 =
//! 80,62,109.50; payments PY/0301 to PY/0306 (18 to 31 Oct) 19,73,016.00 + 47,200.00 + 14,160.00 +
//! 14,860.00 + 47,44,148.00 + 15,00,000.00 = 82,93,384.00. On 31 Oct: 8,41,274.50 + 80,62,109.50 -
//! 82,93,384.00 = 6,10,000.00 Dr. Then PY/0315 (5 Nov) takes 25,000.00, RC/0215 (10 Nov) adds
//! 80,000.00 and PY/0316 (12 Nov) takes 14,860.00: 6,50,140.00 Dr on 12 Nov before the forex contra.
//! With the stored contra (41,000.00 taken) the balance on 12 Nov is 6,09,140.00 Dr; with the
//! contra altered to 41,500.00 in its place it is 6,50,140.00 - 41,500.00 = 6,08,640.00 Dr.
//!
//! The product shows a ledger's balance while a voucher is entered ("Show Current Balance of
//! Ledgers", "Show Balances as on Voucher date": help.tallysolutions.com/f12-configurations-in-txns/,
//! read 2026-12-07); the balance after saving is ours, and an altered voucher saves in the stored
//! one's place (help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06).

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use ledgerly_api::{Api, BalanceChange, Command, LedgerClosing};
use ledgerly_core::{Clock, Decimal, Outcome, Paise, Rate, SignedAmount};
use ledgerly_model::{BaseVoucherKind, Voucher};
use time::OffsetDateTime;
use time::macros::date;

fn forex_sample(dir: &tempfile::TempDir) -> Api {
    ledgerly_sample::forex::create_with_forex(
        &dir.path().join("forex.ledgerly"),
        Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
    )
    .unwrap()
}

/// The forex sample's contra of 12 Nov and the id of the bank it is paid from.
fn stored_contra(api: &Api) -> (Voucher, ledgerly_core::LedgerId) {
    let Outcome::Value(books) = api.books().unwrap() else {
        panic!("books unsupported")
    };
    let bank = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Saptagiri Commercial Bank A/c")
        .unwrap()
        .id;
    let contra = books
        .vouchers
        .values()
        .find(|v| {
            v.date == date!(2026 - 11 - 12)
                && books.masters.voucher_types.get(&v.type_id).unwrap().base
                    == BaseVoucherKind::Contra
        })
        .unwrap()
        .clone();
    (contra, bank)
}

/// The contra typed again as $500 at 83: both lines 41,500.00.
fn at_83(stored: &Voucher) -> Voucher {
    let mut v = stored.clone();
    v.ledger_lines[0].amount = SignedAmount::dr(Paise::new(4_150_000));
    v.ledger_lines[1].amount = SignedAmount::cr(Paise::new(4_150_000));
    v.rare.forex[0].amount.rate = Rate(Decimal::from(83));
    v
}

fn change(out: Outcome<BalanceChange>) -> BalanceChange {
    match out {
        Outcome::Value(c) => c,
        Outcome::Unsupported(u) => panic!("unsupported: {u:?}"),
    }
}

fn dr(paise: i64) -> LedgerClosing {
    LedgerClosing::Balance(SignedAmount::dr(Paise::new(paise)))
}

#[test]
fn an_altered_contra_leaves_the_bank_as_if_it_replaced_the_stored_one() {
    let dir = tempfile::tempdir().unwrap();
    let api = forex_sample(&dir);
    let (stored, bank) = stored_contra(&api);
    let got = change(
        api.balance_change_without(bank, &at_83(&stored), stored.id)
            .unwrap(),
    );
    assert_eq!(
        got.now,
        dr(60_914_000),
        "6,09,140.00 Dr with the stored contra"
    );
    assert_eq!(got.after, dr(60_864_000), "6,50,140.00 - 41,500.00");
}

#[test]
fn an_alteration_that_changes_nothing_leaves_the_balance_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let api = forex_sample(&dir);
    let (stored, bank) = stored_contra(&api);
    let got = change(
        api.balance_change_without(bank, &stored, stored.id)
            .unwrap(),
    );
    assert_eq!(got.now, dr(60_914_000));
    assert_eq!(got.after, got.now);
}

/// Full replay: the figure shown before saving is the trial balance's once the alteration is
/// really saved.
#[test]
fn the_balance_after_is_the_one_the_saved_alteration_gives() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = forex_sample(&dir);
    let (stored, bank) = stored_contra(&api);
    let altered = at_83(&stored);
    let shown = change(
        api.balance_change_without(bank, &altered, stored.id)
            .unwrap(),
    );
    match api.execute(Command::AlterVoucher(altered.clone())).unwrap() {
        Outcome::Value(_) => {}
        Outcome::Unsupported(u) => panic!("alteration unsupported: {u:?}"),
    }
    let saved = change(api.balance_change(bank, &altered).unwrap());
    assert_eq!(shown.after, saved.now);
}
