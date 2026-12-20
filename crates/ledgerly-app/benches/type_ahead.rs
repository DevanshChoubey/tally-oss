//! Times the ledger type-ahead against spec section 8: "Type-ahead over 50k ledgers < 16 ms per
//! keystroke". Each keystroke of a few typed words is one call to `search_ledgers`, the function
//! the voucher screens call when the text in a ledger field changes. Prints the slowest keystroke
//! and whether it is within the target; it does not fail a run (as `company_file` in
//! ledgerly-conformance).
#![allow(
    clippy::unwrap_used,
    clippy::print_stderr,
    reason = "benchmark harness: rule B2 lets benches unwrap, and the run prints its timings"
)]

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use ledgerly_app::screens::voucher_entry::search_ledgers;
use ledgerly_core::{LedgerId, Paise, SignedAmount};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::{Ledger, Masters, ReservedGroup};

const LEDGERS: u64 = 50_000;
const TARGET: Duration = Duration::from_millis(16);
const WORDS: [&str; 8] = [
    "Sharma", "Traders", "Kulkarni", "Freight", "Godavari", "Steel", "Agencies", "Rent",
];

/// 50,000 party ledgers under Sundry Debtors, named from `WORDS` and a number, plus balances.
fn masters() -> (Masters, BTreeMap<LedgerId, SignedAmount>) {
    let mut m = Masters::default();
    let debtors = reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(ReservedGroup::SundryDebtors))
        .unwrap();
    let under = debtors.id;
    for g in reserved_groups() {
        m.groups.insert(g.id, g);
    }
    let mut balances = BTreeMap::new();
    for i in 0..LEDGERS {
        let n = usize::try_from(i).unwrap();
        let name = format!(
            "{} {} {i}",
            WORDS.get(n % WORDS.len()).unwrap(),
            WORDS.get((n / WORDS.len()) % WORDS.len()).unwrap()
        );
        let id = LedgerId(i + 1);
        m.ledgers.insert(
            id,
            Ledger {
                ineligible_itc: None,
                id,
                name,
                aliases: Vec::new(),
                group: Some(under),
                opening: SignedAmount::dr(Paise::ZERO),
                bill_wise: None,
                cost_centres_applicable: false,
                party: None,
                bank: None,
                tax: None,
                gst: None,
                reserved: None,
                tally: None,
                closing_values: Vec::new(),
            },
        );
        balances.insert(id, SignedAmount::dr(Paise::new(i64::try_from(i).unwrap())));
    }
    (m, balances)
}

fn main() {
    let (m, balances) = masters();
    let recents: Vec<LedgerId> = (1..=10).map(LedgerId).collect();
    let mut slowest = Duration::ZERO;
    let mut keystrokes = 0;
    for typed in ["sharma traders 4", "freight", "zz", "kul ste 4999"] {
        for end in 1..=typed.len() {
            let query = &typed[..end];
            let start = Instant::now();
            let items = search_ledgers(&m, query, &recents, &balances);
            slowest = slowest.max(start.elapsed());
            keystrokes += 1;
            assert!(!items.is_empty(), "{query}");
        }
    }
    let verdict = if slowest <= TARGET { "within" } else { "OVER" };
    eprintln!(
        "type-ahead over {LEDGERS} ledgers, slowest of {keystrokes} keystrokes: {slowest:?} \
         ({verdict} the {TARGET:?} target)"
    );
}
