//! S32: a weekly scheduled backup on chosen days of the week, and a monthly one on chosen dates
//! of the month.
//!
//! Provenance (`derived`):
//! - TallyPrime help, "Local Backup" (<https://help.tallysolutions.com/local-backup/>, read
//!   2026-12-06): "For Weekly or Monthly schedules, you can select multiple days of the week or
//!   multiple dates of the month as needed".
//! - Ledgerly runs no background service, so a schedule runs when the company is opened or
//!   closed (`design/PARITY-GAPS.md`, Backups). A backup is due when a chosen day or date has come
//!   since the day of the last scheduled backup; with nothing chosen the old rule stands (seven
//!   days, one calendar month).
//! - Weekdays counted by hand from the calendar: 1 February 2027 is a Monday, 4 February a
//!   Thursday, 8 February a Monday; February 2027 has 28 days (2027 is not a leap year), so a
//!   chosen 31st falls on 28 February there (the same rule as the monthly schedule's own
//!   "31 January to 28 February").
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code: rule B2 lets tests unwrap and panic"
)]

use std::path::Path;

use ledgerly_api::{
    Api, ApiError, BackupDays, BackupFrequency, BackupSettings, DEFAULT_KEEP, parse_backup_dates,
};
use ledgerly_core::{Clock, CompanyId, Outcome, StateCode};
use ledgerly_model::{Address, Company, EntityKind, Features, NegativeStockPolicy};
use time::macros::{date, datetime};
use time::{OffsetDateTime, Weekday};

fn company() -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: "Test Traders".to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: StateCode::new(27).unwrap(),
        pan: None,
        registrations: Vec::new(),
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features: Features::default(),
        negative_stock: NegativeStockPolicy::Block,
        keyboard_preset: None,
    }
}

fn at(when: OffsetDateTime) -> Clock {
    Clock::Fixed(when)
}

fn new_company(dir: &Path) -> Api {
    match Api::create_company(
        &dir.join("traders.ledgerly"),
        &company(),
        at(datetime!(2026-11-21 10:00 UTC)),
    )
    .unwrap()
    {
        Outcome::Value(api) => api,
        Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

fn schedule(api: &mut Api, frequency: BackupFrequency) {
    api.set_backup_settings(&BackupSettings {
        folder: None,
        frequency,
        keep: DEFAULT_KEEP,
    })
    .unwrap();
}

fn due_at(api: &mut Api, when: OffsetDateTime) -> bool {
    api.set_clock(at(when));
    api.scheduled_backup_due().unwrap()
}

#[test]
fn no_days_or_dates_are_stored_until_chosen_and_they_are_kept_as_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    assert_eq!(api.backup_days().unwrap(), BackupDays::default());
    let days = BackupDays {
        weekdays: vec![Weekday::Monday, Weekday::Thursday],
        dates: vec![1, 15, 31],
    };
    api.set_backup_days(&days).unwrap();
    assert_eq!(api.backup_days().unwrap(), days);
}

#[test]
fn a_date_outside_1_to_31_is_refused_and_nothing_is_stored() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    for bad in [0, 32] {
        let err = api
            .set_backup_days(&BackupDays {
                weekdays: Vec::new(),
                dates: vec![1, bad],
            })
            .unwrap_err();
        assert!(matches!(err, ApiError::BackupSetting { .. }), "{err:?}");
    }
    assert_eq!(api.backup_days().unwrap(), BackupDays::default());
}

#[test]
fn typed_dates_read_as_numbers_1_to_31_separated_by_commas() {
    assert_eq!(parse_backup_dates(""), Some(Vec::new()));
    assert_eq!(parse_backup_dates("1, 15"), Some(vec![1, 15]));
    assert_eq!(parse_backup_dates("15,1,15"), Some(vec![1, 15]));
    assert_eq!(parse_backup_dates("31"), Some(vec![31]));
    assert_eq!(parse_backup_dates("0"), None);
    assert_eq!(parse_backup_dates("32"), None);
    assert_eq!(parse_backup_dates("1, fifteen"), None);
}

#[test]
fn weekly_on_monday_and_thursday_is_due_from_each_chosen_day() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    schedule(&mut api, BackupFrequency::Weekly);
    api.set_backup_days(&BackupDays {
        weekdays: vec![Weekday::Monday, Weekday::Thursday],
        dates: Vec::new(),
    })
    .unwrap();
    // Monday 1 February 2027.
    api.set_clock(at(datetime!(2027-02-01 09:00 UTC)));
    api.run_scheduled_backup().unwrap().unwrap();
    assert!(
        !due_at(&mut api, datetime!(2027-02-01 18:00 UTC)),
        "Monday, taken"
    );
    assert!(
        !due_at(&mut api, datetime!(2027-02-03 09:00 UTC)),
        "Wednesday"
    );
    assert!(
        due_at(&mut api, datetime!(2027-02-04 00:30 UTC)),
        "Thursday"
    );
    // Not opened on Thursday: Friday catches up.
    assert!(due_at(&mut api, datetime!(2027-02-05 09:00 UTC)), "Friday");
    api.run_scheduled_backup().unwrap().unwrap();
    assert!(!due_at(&mut api, datetime!(2027-02-07 09:00 UTC)), "Sunday");
    assert!(due_at(&mut api, datetime!(2027-02-08 09:00 UTC)), "Monday");
}

#[test]
fn monthly_on_the_15th_and_31st_is_due_from_each_date_and_the_31st_is_february_s_last_day() {
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    schedule(&mut api, BackupFrequency::Monthly);
    api.set_backup_days(&BackupDays {
        weekdays: Vec::new(),
        dates: vec![15, 31],
    })
    .unwrap();
    api.set_clock(at(datetime!(2027-02-01 09:00 UTC)));
    api.run_scheduled_backup().unwrap().unwrap();
    assert!(!due_at(&mut api, datetime!(2027-02-14 09:00 UTC)));
    assert!(due_at(&mut api, datetime!(2027-02-15 09:00 UTC)));
    api.run_scheduled_backup().unwrap().unwrap();
    assert!(!due_at(&mut api, datetime!(2027-02-27 09:00 UTC)));
    assert!(due_at(&mut api, datetime!(2027-02-28 09:00 UTC)), "31st");
    api.run_scheduled_backup().unwrap().unwrap();
    assert!(!due_at(&mut api, datetime!(2027-03-14 09:00 UTC)));
    assert!(due_at(&mut api, datetime!(2027-03-15 09:00 UTC)));
}

#[test]
fn chosen_days_do_not_apply_to_a_daily_schedule() {
    // Days are for Weekly and dates for Monthly; a daily schedule stays one day after the last.
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    schedule(&mut api, BackupFrequency::Daily);
    api.set_backup_days(&BackupDays {
        weekdays: vec![Weekday::Thursday],
        dates: vec![15],
    })
    .unwrap();
    api.set_clock(at(datetime!(2027-02-01 09:00 UTC)));
    api.run_scheduled_backup().unwrap().unwrap();
    assert!(!due_at(&mut api, datetime!(2027-02-02 08:59 UTC)));
    assert!(due_at(&mut api, datetime!(2027-02-02 09:00 UTC)));
}

#[test]
fn days_are_counted_in_india_time_as_the_backups_screen_shows_them() {
    // Derived: 19:00 UTC on Wednesday 3 February 2027 is 00:30 on Thursday 4 February in India
    // (UTC+05:30), the time the backups screen shows; a Thursday backup is due then.
    let dir = tempfile::tempdir().unwrap();
    let mut api = new_company(dir.path());
    schedule(&mut api, BackupFrequency::Weekly);
    api.set_backup_days(&BackupDays {
        weekdays: vec![Weekday::Thursday],
        dates: Vec::new(),
    })
    .unwrap();
    api.set_clock(at(datetime!(2027-02-01 09:00 UTC)));
    api.run_scheduled_backup().unwrap().unwrap();
    assert!(
        !due_at(&mut api, datetime!(2027-02-03 18:29 UTC)),
        "23:59 Wednesday"
    );
    assert!(
        due_at(&mut api, datetime!(2027-02-03 19:00 UTC)),
        "00:30 Thursday"
    );
}
