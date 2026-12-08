//! The records a screen about some vouchers needs, read without reading the whole log (round s31).
//!
//! The voucher view and the day book name who entered and who changed each voucher. What they
//! read from the log is each voucher's own records (where they are, the trail kept beside the
//! books says) and the journal (the users' names, the accepted assistant drafts), which the Api
//! keeps in memory. The functions that read those facts are given exactly these records, in
//! sequence order, instead of every record of the log.

use std::collections::BTreeSet;

use ledgerly_core::{EventSeq, VoucherId};
use ledgerly_store::trail::Trail;
use ledgerly_store::{AuditRecord, SqliteStore, Store, StoreError};

use crate::ApiError;

/// The journal and every record the trail names for `vouchers`, in sequence order. `fetch` reads
/// one record by its sequence number.
///
/// # Errors
/// What `fetch` returns.
pub(crate) fn records_about(
    journal: &[AuditRecord],
    trail: &Trail,
    vouchers: impl IntoIterator<Item = VoucherId>,
    mut fetch: impl FnMut(EventSeq) -> Result<AuditRecord, ApiError>,
) -> Result<Vec<AuditRecord>, ApiError> {
    let seqs: BTreeSet<EventSeq> = vouchers.into_iter().flat_map(|id| trail.of(id)).collect();
    let mut out = Vec::with_capacity(journal.len() + seqs.len());
    let mut journal = journal.iter().peekable();
    for seq in seqs {
        while let Some(record) = journal.next_if(|r| r.seq < seq) {
            out.push(record.clone());
        }
        out.push(fetch(seq)?);
    }
    out.extend(journal.cloned());
    Ok(out)
}

/// The record `seq` of `store`.
///
/// # Errors
/// [`ApiError::Store`] when it cannot be read, or the log holds no such record.
pub(crate) fn record_at(store: &SqliteStore, seq: EventSeq) -> Result<AuditRecord, ApiError> {
    store
        .events(seq, 1)?
        .into_iter()
        .next()
        .filter(|record| record.seq == seq)
        .ok_or_else(|| {
            StoreError::Encoding(format!(
                "record {} named by the trail is not in the log",
                seq.0
            ))
            .into()
        })
}

/// Round s31: what each screen works out from the records about some vouchers is what it works out
/// from every record of the log.
///
/// Provenance: the expected value of each comparison is the same function run over every record
/// of a log made up in the test (the full read these screens did before this round); nothing is
/// taken from the selection under test.
#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]
mod tests {
    use std::collections::BTreeMap;

    use ledgerly_core::{
        Clock, CompanyId, Date, EventSeq, LedgerId, Month, OffsetDateTime, Paise, SignedAmount,
        StateCode, UserId, VoucherId, VoucherTypeId,
    };
    use ledgerly_model::{
        Address, AiActivity, AiActivityKind, AiFeature, Company, EntityKind, Features, Ledger,
        LedgerLine, MasterSnapshot, NegativeStockPolicy, Voucher, VoucherMode, VoucherStatus,
    };
    use ledgerly_store::load::is_journal;
    use ledgerly_store::trail::Trail;
    use ledgerly_store::{Actor, AuditMeta, AuditRecord, Event, SqliteStore, Store};

    use super::records_about;

    /// A small linear congruential generator, so each log is the same on every run.
    struct Lcg(u64);

    impl Lcg {
        fn below(&mut self, n: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) % n
        }
    }

    fn voucher(id: u64, paise: i64) -> Voucher {
        let line = |ledger, amount| LedgerLine {
            ineligible_itc: None,
            ledger: LedgerId(ledger),
            amount,
            bills: Vec::new().into(),
            cost: Vec::new().into(),
            bank: None,
        };
        Voucher {
            id: VoucherId(id),
            type_id: VoucherTypeId(1),
            number: Some(format!("V{id}").into()),
            series: None,
            date: Date::from_calendar_date(2026, Month::May, 1).unwrap(),
            supply_date: None,
            payment_date: None,
            status: VoucherStatus::Regular,
            mode: VoucherMode::AsVoucher,
            party: None,
            place_of_supply: None,
            reverse_charge: false,
            reference: None,
            reference_date: None,
            narration: Box::default(),
            ledger_lines: vec![
                line(10, SignedAmount::dr(Paise::new(paise))),
                line(20, SignedAmount::cr(Paise::new(paise))),
            ],
            inventory_lines: Vec::new().into(),
            gst: None,
            tally: None,
            extra: BTreeMap::new().into(),
            price_level: None,
            forex: Vec::new().into(),
            additional_costs: Vec::new().into(),
        }
    }

    fn ledger(id: u64, name: String) -> Ledger {
        Ledger {
            ineligible_itc: None,
            id: LedgerId(id),
            name,
            aliases: Vec::new(),
            group: None,
            opening: SignedAmount::dr(Paise::ZERO),
            bill_wise: None,
            cost_centres_applicable: false,
            party: None,
            bank: None,
            tax: None,
            gst: None,
            reserved: None,
            tally: None,
        }
    }

    fn actor(rng: &mut Lcg) -> Actor {
        let user = UserId(rng.below(4));
        match rng.below(3) {
            0 => Actor::User(user),
            1 => Actor::Import {
                job: "import".to_owned(),
                on_behalf_of: user,
            },
            _ => Actor::Assistant {
                model: "model".to_owned(),
                on_behalf_of: user,
            },
        }
    }

    fn accepted(voucher: VoucherId, feature: AiFeature) -> Event {
        Event::AiActivityRecorded(AiActivity {
            feature,
            provider: "local".to_owned(),
            model_version: "1".to_owned(),
            prompt_template_version: "1".to_owned(),
            input_label: "bill.png".to_owned(),
            input_hash: String::new(),
            kind: AiActivityKind::DraftAccepted {
                draft: EventSeq(1),
                voucher: Some(voucher),
                human_edits_json: None,
            },
        })
    }

    /// A made-up log of `n` records: posts (some of an id posted before and deleted), alters,
    /// cancels, deletes, users' names, accepted drafts, deleted ledgers and budget and cheque range
    /// settings, under several actors.
    fn log(seed: u64, n: u64) -> Vec<AuditRecord> {
        let mut rng = Lcg(seed);
        let mut live: Vec<u64> = Vec::new();
        let mut gone: Vec<u64> = Vec::new();
        let mut next = 1;
        let mut out = Vec::new();
        for seq in 1..=n {
            let event = match rng.below(12) {
                0..=3 => {
                    let id = if !gone.is_empty() && rng.below(4) == 0 {
                        gone.remove(0)
                    } else {
                        next += 1;
                        next
                    };
                    live.push(id);
                    Event::VoucherPosted(voucher(id, 100))
                }
                4 | 5 if !live.is_empty() => {
                    let id = live[usize::try_from(rng.below(live.len() as u64)).unwrap()];
                    Event::VoucherAltered {
                        before: voucher(id, 100),
                        after: voucher(id, 200),
                    }
                }
                6 if !live.is_empty() => {
                    let id = live[usize::try_from(rng.below(live.len() as u64)).unwrap()];
                    Event::VoucherCancelled {
                        before: voucher(id, 100),
                    }
                }
                7 if !live.is_empty() => {
                    let id = live.remove(usize::try_from(rng.below(live.len() as u64)).unwrap());
                    gone.push(id);
                    Event::VoucherDeleted {
                        before: voucher(id, 100),
                    }
                }
                8 => Event::SettingChanged {
                    key: format!("user.{}.name", rng.below(4)),
                    before: String::new(),
                    after: format!("Name {}", rng.below(1_000)),
                },
                9 => accepted(
                    VoucherId(rng.below(next + 2)),
                    [AiFeature::BillReading, AiFeature::PlainWords]
                        [usize::try_from(rng.below(2)).unwrap()],
                ),
                10 => Event::MasterDeleted(MasterSnapshot::Ledger(ledger(
                    rng.below(5),
                    format!("Ledger {}", rng.below(1_000)),
                ))),
                _ => Event::SettingChanged {
                    key: [
                        crate::budgets::BUDGETS_KEY,
                        crate::cheque_ranges::CHEQUE_RANGES_KEY,
                    ][usize::try_from(rng.below(2)).unwrap()]
                    .to_owned(),
                    before: String::new(),
                    after: ["", "[]", "not a list"][usize::try_from(rng.below(3)).unwrap()]
                        .to_owned(),
                },
            };
            let mut hash = [0_u8; 32];
            hash[..8].copy_from_slice(&seq.to_le_bytes());
            out.push(AuditRecord {
                seq: EventSeq(seq),
                prev_hash: [0; 32],
                hash,
                meta: AuditMeta {
                    actor: actor(&mut rng),
                    at: OffsetDateTime::UNIX_EPOCH,
                    reason: None,
                    app_version: "test".to_owned(),
                },
                event,
            });
        }
        out
    }

    /// The journal and the records about `ids`, as the Api reads them.
    fn about(all: &[AuditRecord], ids: &[VoucherId]) -> Vec<AuditRecord> {
        let journal: Vec<AuditRecord> = all
            .iter()
            .filter(|r| is_journal(&r.event))
            .cloned()
            .collect();
        let trail = Trail::of_records(all);
        records_about(&journal, &trail, ids.iter().copied(), |seq| {
            Ok(all[usize::try_from(seq.0 - 1).unwrap()].clone())
        })
        .unwrap()
    }

    fn ids(all: &[AuditRecord]) -> Vec<VoucherId> {
        let mut ids: Vec<VoucherId> = (0..all.len() as u64 + 3).map(VoucherId).collect();
        ids.dedup();
        ids
    }

    #[test]
    fn the_voucher_view_reads_from_the_records_about_its_voucher_what_the_whole_log_gives() {
        for seed in 0..60 {
            let all = log(seed, 300);
            for id in ids(&all) {
                let expected = crate::voucher_audit::audit_of(&all, id);
                assert_eq!(
                    crate::voucher_audit::audit_of(&about(&all, &[id]), id),
                    expected,
                    "seed {seed}, voucher {}",
                    id.0
                );
            }
        }
    }

    #[test]
    fn the_day_book_reads_from_the_records_about_its_rows_what_the_whole_log_gives() {
        let shown = |entries: BTreeMap<VoucherId, crate::day_book_meta::Entry>,
                     ids: &[VoucherId]| {
            entries
                .into_iter()
                .filter(|(id, _)| ids.contains(id))
                .map(|(id, e)| (id, e.by, e.origin))
                .collect::<Vec<_>>()
        };
        for seed in 0..60 {
            let all = log(seed, 300);
            let mut rng = Lcg(seed + 1_000);
            let rows: Vec<VoucherId> = ids(&all)
                .into_iter()
                .filter(|_| rng.below(3) == 0)
                .collect();
            let expected = shown(crate::day_book_meta::entered(&all), &rows);
            let got = shown(crate::day_book_meta::entered(&about(&all, &rows)), &rows);
            assert_eq!(got, expected, "seed {seed}");
        }
    }

    /// The name in the last `MasterDeleted` record of `ledger`: what the refusal read before.
    fn last_deleted_name(records: &[AuditRecord], id: LedgerId) -> Option<String> {
        records.iter().rev().find_map(|r| {
            if let Event::MasterDeleted(MasterSnapshot::Ledger(l)) = &r.event
                && l.id == id
            {
                Some(l.name.clone())
            } else {
                None
            }
        })
    }

    #[test]
    fn deleted_names_budgets_and_cheque_ranges_read_from_the_trail_and_journal_what_the_whole_log_gives()
     {
        for seed in 0..60 {
            let all = log(seed, 300);
            let journal: Vec<AuditRecord> = all
                .iter()
                .filter(|r| is_journal(&r.event))
                .cloned()
                .collect();
            let trail = Trail::of_records(&all);
            for ledger in 0..6 {
                let ledger = LedgerId(ledger);
                assert_eq!(
                    trail.deleted_ledger(ledger).map(str::to_owned),
                    last_deleted_name(&all, ledger),
                    "seed {seed}"
                );
            }
            assert_eq!(
                format!("{:?}", crate::budgets::budgets_in(&journal)),
                format!("{:?}", crate::budgets::budgets_in(&all)),
                "seed {seed}"
            );
            assert_eq!(
                format!("{:?}", crate::cheque_ranges::ranges_in(&journal)),
                format!("{:?}", crate::cheque_ranges::ranges_in(&all)),
                "seed {seed}"
            );
        }
    }

    fn company() -> Company {
        Company {
            ineligible_itc_default: None,
            id: CompanyId(7),
            name: "Example Traders".to_owned(),
            mailing_name: None,
            address: Address {
                lines: Vec::new(),
                pincode: None,
                state: Some(StateCode::new(29).unwrap()),
                country: String::new(),
            },
            state: StateCode::new(29).unwrap(),
            pan: None,
            registrations: Vec::new(),
            fy_start: Date::from_calendar_date(2026, Month::April, 1).unwrap(),
            books_begin: Date::from_calendar_date(2026, Month::April, 1).unwrap(),
            entity_kind: EntityKind::Company,
            features: Features::default(),
            negative_stock: NegativeStockPolicy::Warn,
            keyboard_preset: None,
        }
    }

    #[test]
    fn the_upgrade_reads_the_newest_record_the_whole_log_ends_with() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = SqliteStore::create(
            &dir.path().join("books.ledgerly"),
            &company(),
            Clock::Fixed(OffsetDateTime::UNIX_EPOCH),
        )
        .unwrap();
        let mut rng = Lcg(7);
        for round in 0..40 {
            assert_eq!(
                crate::events::newest(&store).unwrap(),
                crate::events::read_all(&store).unwrap().pop(),
                "after {round} commits"
            );
            let events: Vec<Event> = (0..=rng.below(3))
                .map(|i| Event::SettingChanged {
                    key: format!("s31.{round}.{i}"),
                    before: String::new(),
                    after: rng.below(100).to_string(),
                })
                .collect();
            let meta = AuditMeta {
                actor: actor(&mut rng),
                at: OffsetDateTime::UNIX_EPOCH,
                reason: None,
                app_version: format!("0.{round}.0"),
            };
            store.commit(&events, &meta).unwrap();
        }
    }
}
