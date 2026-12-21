//! Wrong passwords from other computers (round s110): each further one makes the next try wait
//! longer.
//!
//! A computer that knows the code of a shared company may ask for a sign-in as often as it likes,
//! so a program there could try passwords one after another, as fast as they are checked. The
//! computer that keeps the company counts the wrong ones, for each computer and for each user name,
//! and answers no try before its wait is over. Somebody who mistypes a password a few times waits
//! for nothing. The computer that keeps the company never waits: [`crate::Api::sign_in`] there does
//! not come through here, so nobody on the network can keep a user out of it.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// Wrong passwords in a row before the first wait.
const FREE: u32 = 3;
/// The wait after the next one; it doubles with each further one.
const FIRST_WAIT: Duration = Duration::from_secs(5);
/// The longest wait: 288 tries a day.
const LONGEST_WAIT: Duration = Duration::from_mins(5);
/// How long after its last wrong password a computer or a name is forgotten.
const REMEMBERED: Duration = Duration::from_hours(1);

/// Who a wrong password is counted against.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Against {
    /// The computer it came from.
    Computer(IpAddr),
    /// The computer it came from, by the name it gave, when its address is not known.
    Named(String),
    /// The user name it was for, known or not: a wait does not tell which names there are.
    User(String),
}

/// The wrong passwords in a row, and when the last came.
#[derive(Debug, Clone, Copy)]
struct Wrong {
    times: u32,
    last: Instant,
}

/// How long the next try waits after `times` wrong passwords in a row.
fn wait_after(times: u32) -> Duration {
    let Some(further) = times.checked_sub(FREE.saturating_add(1)) else {
        return Duration::ZERO;
    };
    let factor = 2_u32.checked_pow(further).unwrap_or(u32::MAX);
    FIRST_WAIT.saturating_mul(factor).min(LONGEST_WAIT)
}

/// The wrong passwords other computers sent for the open company.
#[derive(Debug, Clone, Default)]
pub(crate) struct Guesses(BTreeMap<Against, Wrong>);

/// One try to sign in: the computer it came from and the user name.
#[derive(Debug, Clone)]
pub(crate) struct Try([Against; 2]);

impl Try {
    /// A try for the user `name` from the computer at `address`, which calls itself `computer`.
    pub(crate) fn new(address: Option<IpAddr>, computer: &str, name: &str) -> Self {
        Self([
            address.map_or_else(|| Against::Named(computer.to_owned()), Against::Computer),
            Against::User(name.trim().to_lowercase()),
        ])
    }
}

impl Guesses {
    /// How long `tried` has to wait at `now`; `None` when it may be answered.
    pub(crate) fn wait(&self, tried: &Try, now: Instant) -> Option<Duration> {
        tried
            .0
            .iter()
            .filter_map(|against| self.0.get(against))
            .map(|wrong| {
                wait_after(wrong.times).saturating_sub(now.saturating_duration_since(wrong.last))
            })
            .max()
            .filter(|wait| !wait.is_zero())
    }

    /// Counts a wrong password at `now`.
    pub(crate) fn wrong(&mut self, tried: &Try, now: Instant) {
        self.0
            .retain(|_, wrong| now.saturating_duration_since(wrong.last) < REMEMBERED);
        for against in &tried.0 {
            let wrong = self.0.entry(against.clone()).or_insert(Wrong {
                times: 0,
                last: now,
            });
            wrong.times = wrong.times.saturating_add(1);
            wrong.last = now;
        }
    }

    /// Forgets the computer and the name of a try with the right password.
    pub(crate) fn right(&mut self, tried: &Try) {
        for against in &tried.0 {
            self.0.remove(against);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Provenance: `derived` from the rule above: three wrong passwords are free, the fourth makes
    //! the next try wait 5 s, and each further one twice as long, up to 5 minutes: 5, 10, 20, 40,
    //! 80, 160, then 300 (not 320).
    use super::*;

    fn from(last: u8, name: &str) -> Try {
        Try::new(Some(IpAddr::from([192, 168, 1, last])), "DESK", name)
    }

    #[test]
    fn the_wait_doubles_after_the_third_wrong_password() {
        let waits: Vec<u64> = (0..=12).map(|n| wait_after(n).as_secs()).collect();
        assert_eq!(waits, [0, 0, 0, 0, 5, 10, 20, 40, 80, 160, 300, 300, 300]);
        assert_eq!(wait_after(u32::MAX), LONGEST_WAIT);
    }

    #[test]
    fn a_computer_waits_whatever_name_it_tries_and_a_name_whatever_computer() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut guesses = Guesses::default();
        for _ in 0..4 {
            assert_eq!(guesses.wait(&from(7, "Meera"), start), None);
            guesses.wrong(&from(7, "Meera"), start);
        }
        let left = |guesses: &Guesses, tried: &Try, s| guesses.wait(tried, at(s));
        let five = Some(Duration::from_secs(5));
        assert_eq!(left(&guesses, &from(7, "Meera"), 0), five);
        assert_eq!(left(&guesses, &from(7, "Asha"), 0), five);
        assert_eq!(left(&guesses, &from(8, " meera"), 0), five);
        // Another person on another computer waits for nothing.
        assert_eq!(left(&guesses, &from(8, "Asha"), 0), None);
        assert_eq!(
            left(&guesses, &from(7, "Meera"), 3),
            Some(Duration::from_secs(2))
        );
        assert_eq!(left(&guesses, &from(7, "Meera"), 5), None);

        // The fifth wrong one, at 5 s: 10 s from then.
        guesses.wrong(&from(7, "Meera"), at(5));
        assert_eq!(
            left(&guesses, &from(7, "Meera"), 6),
            Some(Duration::from_secs(9))
        );
        assert_eq!(left(&guesses, &from(7, "Meera"), 15), None);

        // The right one starts the count again.
        guesses.right(&from(7, "Meera"));
        guesses.wrong(&from(7, "Meera"), at(16));
        assert_eq!(left(&guesses, &from(7, "Meera"), 16), None);
    }

    #[test]
    fn a_computer_is_forgotten_after_an_hour() {
        let start = Instant::now();
        let mut guesses = Guesses::default();
        for _ in 0..9 {
            guesses.wrong(&from(7, "Meera"), start);
        }
        guesses.wrong(&from(8, "Asha"), start + REMEMBERED);
        assert_eq!(guesses.0.len(), 2);
    }
}
