//! What a voucher holds here that no export carries, kept when an export overwrites it (round
//! s110).
//!
//! A voucher of the books is replaced by the export's in two ways: a pull again
//! ([`crate::repull`]) and a transactions file with overwrite on ([`crate::file_import`]). The
//! import's own FAQ has "the existing voucher gets overwritten"
//! (<https://help.tallysolutions.com/import-data-faq/>, read 2026-12-21), which says what happens
//! to what the file states. It cannot state the date the bank cleared a line, an input credit mark,
//! a bill's due date, a TDS or payroll working or the other details below, so an overwrite that
//! took the file alone would lose them with nothing said, and a second pull of the same export
//! would change the books.
//!
//! - A detail of the whole voucher (dates of supply and payment, price level, e-commerce operator
//!   and the like) is kept.
//! - A detail of a line is kept on the same line: the same ledger, side and amount, or the only
//!   lines of that ledger and side when the amount changed.
//! - What rests on the amounts, a bank date, foreign currency amounts and a working of tax or pay,
//!   is kept while they are the same. When the export changes them the overwrite is refused with
//!   the reason: the working would describe a voucher that is no longer there.
//! - A voucher entered here has cost centres that its own export leaves out
//!   ([`crate::file_export`]), so a file that gives a line none does not take them away.
//! - What an item line refers to here and no export says (round s111), its Order No. with the due date
//!   and pre-closed quantity, and a share of the cost, is kept while the line has the same goods
//!   for the same money.
//! - A fact that rests on no amount (round s111), the address of delivery and what an advance is for,
//!   is kept while the voucher has the same type and party.
//! - What is left with no line to be on is named.

use ledgerly_core::{Date, DrCr, LedgerId, Paise};
use ledgerly_model::{
    GstHistory, InventoryLine, LedgerLine, Masters, PartyDetails, Voucher, VoucherStatus,
};

use crate::same_goods::{forex_stays, same_goods};

/// A line's ledger, whether it is a debit, and its amount.
type Posting = (LedgerId, bool, Paise);

fn posting(line: &LedgerLine) -> Posting {
    (
        line.ledger,
        line.amount.side == DrCr::Dr,
        line.amount.amount,
    )
}

/// What the lines post, however they are ordered.
fn postings(v: &Voucher) -> Vec<Posting> {
    let mut all: Vec<Posting> = v.ledger_lines.iter().map(posting).collect();
    all.sort_unstable();
    all
}

/// Whether `key` of a voucher's kept details is a working of this program (`tds.working`). A tag
/// of an export is in capitals, and an attribute starts with `@`.
pub(crate) fn is_working(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_lowercase())
}

/// Whether `key` is a fact entered here that no amount of the voucher changes: the address of delivery
/// of a sale (rule 46(o)) or what an advance is for, its rate and place (rule 50).
pub(crate) fn is_fact(key: &str) -> bool {
    key.starts_with("gst.delivery.") || key == "gst.advance" || key.starts_with("gst.advance.")
}

/// The date the bank cleared `line`.
fn cleared(line: &LedgerLine) -> Option<Date> {
    line.rare.bank.as_ref().and_then(|b| b.bank_date)
}

fn ledger_name(masters: &Masters, id: LedgerId) -> String {
    masters
        .ledgers
        .get(&id)
        .map_or_else(|| format!("ledger {}", id.0), |l| format!("'{}'", l.name))
}

/// Whether an export that has `given` for a party says nothing of a number: it has none, and no
/// dated registrations, which would say that there was none from a day.
fn no_number(given: &PartyDetails) -> bool {
    given.registration_changes.is_empty() && given.gstin.is_none() && given.uin.is_none()
}

/// The party details of a ledger after an import: the export's `given`, with what `held`, the one in
/// the books, has and the export has none of. An export that leaves a field out reads the same as
/// one that has it empty, so a GSTIN entered here is not taken away by it, nor is the registration
/// it belongs to; that is said ([`registration_note`]).
pub(crate) fn party(held: &PartyDetails, mut given: PartyDetails) -> PartyDetails {
    given.pan = given.pan.or_else(|| held.pan.clone());
    if !given.registration_changes.is_empty() {
        return crate::party_history::merged(held, given);
    }
    let now = held.latest();
    given.state = given.state.or(now.state);
    given.address.state = given.address.state.or(now.address.state);
    if given.address.lines.is_empty() {
        given.address.lines.clone_from(&now.address.lines);
    }
    if given.address.pincode.is_none() {
        given.address.pincode.clone_from(&now.address.pincode);
    }
    if given.address.country.is_empty() {
        given.address.country.clone_from(&now.address.country);
    }
    if no_number(&given) && (now.gstin.is_some() || now.uin.is_some()) {
        // A dated change has an address of its own, which the export's cannot be told from.
        let address = if held.registration_changes.is_empty() {
            given.address
        } else {
            held.address.clone()
        };
        return PartyDetails {
            pan: given.pan,
            address,
            ..held.clone()
        };
    }
    crate::party_history::merged(held, given)
}

/// What to say when [`party`] kept a GSTIN or UIN that the export does not have.
pub(crate) fn registration_note(held: &PartyDetails, given: &PartyDetails) -> Option<String> {
    let now = held.latest();
    let number = match (&now.gstin, &now.uin) {
        (Some(g), _) => g.as_str(),
        (None, Some(u)) => u.as_str(),
        (None, None) => return None,
    };
    no_number(given).then(|| {
        format!(
            "the export gives it no GSTIN and the books have {number}, which was kept with its \
             registration. If the party is not registered any more, change the ledger here"
        )
    })
}

/// The dated GST rates of an item after an import, and what to say: `held` in the books, `given` as
/// taken from the export, and `unread`, every taxable entry of an export that has others which were
/// not taken (an exemption, a rate of the stock group).
///
/// An export with no GST details says nothing, and the held rates stay. One with an entry that was
/// not taken says that a rate ended: a held rate that is one of its own was read from it by an
/// import that let it run on, and goes. Rates that are not in the export were set here; they stay,
/// all of them, and the user is asked to check them.
pub(crate) fn rates(
    held: &[GstHistory],
    given: Vec<GstHistory>,
    unread: Option<&[GstHistory]>,
) -> (Vec<GstHistory>, Option<String>) {
    let Some(from_export) = unread else {
        let kept = if given.is_empty() {
            held.to_vec()
        } else {
            given
        };
        return (kept, None);
    };
    if held.is_empty() || held == given {
        return (given, None);
    }
    if held.iter().any(|h| !from_export.contains(h)) {
        let note = "some of its GST details in the export were not taken, so the GST rates set \
                    here were kept as they are; check them against the export";
        return (held.to_vec(), Some(note.to_owned()));
    }
    let gone: Vec<String> = held
        .iter()
        .filter(|h| !given.contains(h))
        .map(|h| h.effective_from.to_string())
        .collect();
    let note = (!gone.is_empty()).then(|| {
        format!(
            "its GST rate from {} was taken away here: the export has a later entry that is not \
             imported, and the rate would run on past it. Set the item's GST details here",
            gone.join(", ")
        )
    });
    (given, note)
}

/// Whether the GST of `a` and `b` is worked out on the same things: date and date of supply, type,
/// mode, party, place of supply, reverse charge and lines. The tracking number and the order that a
/// line is against change no tax.
pub(crate) fn same_supply(masters: &Masters, a: &Voucher, b: &Voucher) -> bool {
    a.date == b.date
        && a.rare.supply_date == b.rare.supply_date
        && a.type_id == b.type_id
        && a.mode == b.mode
        && a.party == b.party
        && a.place_of_supply == b.place_of_supply
        && a.reverse_charge == b.reverse_charge
        && (a.ledger_lines == b.ledger_lines
            || crate::same_ledger::same_postings(&a.ledger_lines, &b.ledger_lines))
        && same_goods(masters, &a.inventory_lines, &b.inventory_lines)
}

/// Gives `after`, the voucher as an export has it, what `before`, the one in the books, holds that
/// no export carries (see the module docs). Returns a note for each detail that has no line left.
///
/// # Errors
/// Why `before` cannot be overwritten: a detail rests on amounts that `after` changes.
pub(crate) fn keep(
    masters: &Masters,
    before: &Voucher,
    after: &mut Voucher,
) -> Result<Vec<String>, String> {
    keep_details(before, after);
    if leaves_the_books(before, after)
        && let Some((on, line)) = before
            .ledger_lines
            .iter()
            .find_map(|l| cleared(l).map(|on| (on, l)))
    {
        return Err(format!(
            "the bank cleared its line for {} on {on}, and the export takes the voucher out of the \
             books. Remove the bank date first",
            ledger_name(masters, line.ledger)
        ));
    }
    // A cancelled voucher has no amounts, so nothing on its lines is left to keep. The rest stays
    // with it, its working too, as when it is cancelled here.
    if after.status == VoucherStatus::Cancelled {
        if before.status != VoucherStatus::Cancelled {
            after.ledger_lines = Vec::new().into();
            after.inventory_lines = Vec::new().into();
        }
        copy_workings(before, after);
        after.rare.shrink();
        return Ok(Vec::new());
    }
    let mut notes = keep_lines(masters, before, after)?;
    notes.extend(keep_line_refs(masters, before, after));
    notes.extend(keep_facts(before, after));
    keep_forex(masters, before, after)?;
    keep_workings(before, after)?;
    after.rare.shrink();
    Ok(notes)
}

/// Whether the overwrite takes a voucher that counts out of the books.
fn leaves_the_books(before: &Voucher, after: &Voucher) -> bool {
    let counts = |v: &Voucher| match v.status {
        VoucherStatus::Regular | VoucherStatus::PostDated => true,
        VoucherStatus::Optional | VoucherStatus::Cancelled => false,
    };
    counts(before) && !counts(after)
}

/// The details of the whole voucher.
fn keep_details(before: &Voucher, after: &mut Voucher) {
    let (held, same_type) = (&before.rare, before.type_id == after.type_id);
    if after.rare.series.is_none() && same_type && held.series.is_some() {
        after.rare.series.clone_from(&held.series);
    }
    if after.rare.supply_date.is_none() && held.supply_date.is_some() {
        after.rare.supply_date = held.supply_date;
    }
    if after.rare.payment_date.is_none() && held.payment_date.is_some() {
        after.rare.payment_date = held.payment_date;
    }
    // Round s25: an export has no price level.
    if after.rare.price_level.is_none() && held.price_level.is_some() {
        after.rare.price_level.clone_from(&held.price_level);
    }
    if after.rare.additional_costs.is_empty() && !held.additional_costs.is_empty() {
        after
            .rare
            .additional_costs
            .clone_from(&held.additional_costs);
    }
    // Round s94: nor what the goods of a delivery note move for.
    if after.rare.delivery_purpose.is_none() && held.delivery_purpose.is_some() {
        after.rare.delivery_purpose = held.delivery_purpose;
    }
    // Round s99: nor the e-commerce operator of a sale.
    if after.rare.ecommerce.is_none() && held.ecommerce.is_some() {
        after.rare.ecommerce = held.ecommerce;
    }
    // Round s110: nor the day a supplier's bill was accepted.
    if after.rare.acceptance_date.is_none() && held.acceptance_date.is_some() {
        after.rare.acceptance_date = held.acceptance_date;
    }
    // Round s105: nor that a debit note was raised on a customer, which stands while the voucher
    // is of the type it was stated on.
    if held.customer_debit_note && same_type {
        after.rare.customer_debit_note = true;
    }
}

/// The details of the lines: bank instrument and date, input credit mark, bills' due dates.
fn keep_lines(
    masters: &Masters,
    before: &Voucher,
    after: &mut Voucher,
) -> Result<Vec<String>, String> {
    let own = before.tally.is_none();
    let mut taken = vec![false; after.ledger_lines.len()];
    let mut unplaced: Vec<&LedgerLine> = Vec::new();
    for held in &before.ledger_lines {
        let bank_date = cleared(held);
        let place = after
            .ledger_lines
            .iter()
            .zip(&taken)
            .position(|(line, used)| !used && posting(line) == posting(held));
        let line = place.and_then(|at| {
            if let Some(used) = taken.get_mut(at) {
                *used = true;
            }
            after.ledger_lines.get_mut(at)
        });
        match (line, bank_date) {
            (Some(line), _) => {
                if line.rare.is_empty() && !held.rare.is_empty() {
                    line.rare = held.rare.clone();
                }
                if own && line.cost.is_empty() {
                    line.cost.clone_from(&held.cost);
                }
                keep_due_dates(held, line);
            }
            (None, Some(on)) => {
                return Err(format!(
                    "the bank cleared its line for {} on {on}, and the export changes or drops \
                     that line. Remove the bank date first",
                    ledger_name(masters, held.ledger)
                ));
            }
            (None, None) => unplaced.push(held),
        }
    }
    let mut notes = Vec::new();
    for held in &unplaced {
        // The only lines of the ledger on that side are the same lines with another amount.
        let peers = unplaced
            .iter()
            .filter(|l| l.ledger == held.ledger && l.amount.side == held.amount.side);
        let mut agree = peers.clone().all(|l| l.rare == held.rare);
        let mut open: Vec<&mut LedgerLine> = after
            .ledger_lines
            .iter_mut()
            .zip(&taken)
            .filter(|(l, used)| {
                !**used && l.ledger == held.ledger && l.amount.side == held.amount.side
            })
            .map(|(l, _)| l)
            .collect();
        // One cheque pays one line.
        agree &= held.rare.bank.is_none() || (open.len() == 1 && peers.count() == 1);
        for line in &mut open {
            keep_due_dates(held, line);
            if agree && line.rare.is_empty() && !held.rare.is_empty() {
                line.rare = held.rare.clone();
            }
        }
        let rare = !held.rare.is_empty() && (open.is_empty() || !agree);
        let cost = own && !held.cost.is_empty() && open.iter().all(|l| l.cost.is_empty());
        if rare || cost {
            notes.push(lost(masters, held, rare, cost));
        }
    }
    notes.dedup();
    Ok(notes)
}

/// Names what a line held that has no line to be on.
fn lost(masters: &Masters, held: &LedgerLine, rare: bool, cost: bool) -> String {
    let mut what = Vec::new();
    if rare && held.rare.bank.is_some() {
        what.push("bank details");
    }
    if rare && held.rare.ineligible_itc.is_some() {
        what.push("input credit mark");
    }
    if cost {
        what.push("cost centres");
    }
    format!(
        "the {} set here on its line for {} could not be kept: the export has other lines or \
         amounts for that ledger. Check the voucher",
        what.join(" and "),
        ledger_name(masters, held.ledger)
    )
}

/// The due date and credit days of each bill of `held` that `line` still has.
fn keep_due_dates(held: &LedgerLine, line: &mut LedgerLine) {
    if held
        .bills
        .iter()
        .all(|b| b.due_date.is_none() && b.credit_days.is_none())
    {
        return;
    }
    for bill in &mut line.bills {
        let same = held
            .bills
            .iter()
            .find(|b| b.kind == bill.kind && b.name == bill.name);
        if let Some(b) = same
            && bill.due_date.is_none()
            && bill.credit_days.is_none()
        {
            bill.due_date = b.due_date;
            bill.credit_days = b.credit_days;
        }
    }
}

/// What the item lines refer to that no export carries (round s111). Returns a note for each line of
/// `before` whose goods, quantity or amount `after` does not have any more.
fn keep_line_refs(masters: &Masters, before: &Voucher, after: &mut Voucher) -> Vec<String> {
    let mut taken = vec![false; after.inventory_lines.len()];
    let mut notes = Vec::new();
    for held in &before.inventory_lines {
        // A line with nothing to keep takes its place too, so that a later one gets its own.
        let place = after
            .inventory_lines
            .iter()
            .zip(&taken)
            .position(|(line, used)| {
                let (a, b) = (std::slice::from_ref(held), std::slice::from_ref(line));
                !used && same_goods(masters, a, b)
            });
        let line = place.and_then(|at| {
            if let Some(used) = taken.get_mut(at) {
                *used = true;
            }
            after.inventory_lines.get_mut(at)
        });
        let refs = &held.refs;
        let Some(line) = line else {
            notes.extend(refs_lost(masters, held));
            continue;
        };
        if line.refs.order.is_none() {
            line.refs.order.clone_from(&refs.order);
        }
        line.refs.due = line.refs.due.or(refs.due);
        line.refs.cost_allocation = line.refs.cost_allocation.or(refs.cost_allocation);
        if line.refs.preclose.is_none() {
            line.refs.preclose.clone_from(&refs.preclose);
        }
    }
    notes
}

/// Names what an item line referred to here that has no line to be on.
fn refs_lost(masters: &Masters, held: &InventoryLine) -> Option<String> {
    let refs = &held.refs;
    let mut what = Vec::new();
    if let Some(order) = &refs.order {
        what.push(format!("Order No. {order}"));
    }
    if refs.due.is_some() {
        what.push("due date".to_owned());
    }
    if refs.preclose.is_some() {
        what.push("pre-closed quantity".to_owned());
    }
    if refs.cost_allocation.is_some() {
        what.push("share of the cost".to_owned());
    }
    (!what.is_empty()).then(|| {
        format!(
            "the {} set here on its line for '{}' could not be kept: the export has other lines, \
             quantities or amounts for it. Check the voucher",
            what.join(" and "),
            masters.item_name(held.item)
        )
    })
}

/// The amounts in a foreign currency (round s26), kept by the position of their line.
fn keep_forex(masters: &Masters, before: &Voucher, after: &mut Voucher) -> Result<(), String> {
    if before.rare.forex.is_empty() || !after.rare.forex.is_empty() {
        return Ok(());
    }
    if !forex_stays(masters, before, after) {
        return Err(
            "it has amounts in a foreign currency, which the export does not carry, and the \
             export changes its lines"
                .to_owned(),
        );
    }
    after.rare.forex.clone_from(&before.rare.forex);
    Ok(())
}

/// The workings kept with the voucher: of TDS and TCS, of pay, of an input credit adjustment, of a
/// challan.
fn keep_workings(before: &Voucher, after: &mut Voucher) -> Result<(), String> {
    let lacks =
        |key: &&String| is_working(key) && !is_fact(key) && !after.rare.extra.contains_key(*key);
    let Some(first) = before.rare.extra.keys().find(lacks) else {
        return Ok(());
    };
    if before.date != after.date
        || before.party != after.party
        || before.type_id != after.type_id
        || postings(before) != postings(after)
    {
        return Err(format!(
            "a working is kept with it here ({first}), which the export does not carry, and the \
             export changes its date, type, party or amounts. Alter or delete it here first"
        ));
    }
    for (key, value) in before.rare.extra.iter().filter(|(k, _)| is_working(k)) {
        if !is_fact(key) && !after.rare.extra.contains_key(key) {
            after.rare.extra.insert(key.clone(), value.clone());
        }
    }
    Ok(())
}

/// The facts that rest on no amount ([`is_fact`]). Returns what to say when the export gives the voucher
/// another type or party, whose facts they are not.
fn keep_facts(before: &Voucher, after: &mut Voucher) -> Option<String> {
    let lacks = |key: &&String| is_fact(key) && !after.rare.extra.contains_key(*key);
    let first = before.rare.extra.keys().find(lacks)?;
    if before.type_id != after.type_id || before.party != after.party {
        let what = if first.starts_with("gst.delivery.") {
            "address of delivery"
        } else {
            "details of its advance"
        };
        return Some(format!(
            "the {what} set here could not be kept: the export gives the voucher another type or \
             party. Check the voucher"
        ));
    }
    for (key, value) in before.rare.extra.iter().filter(|(k, _)| is_fact(k)) {
        if !after.rare.extra.contains_key(key) {
            after.rare.extra.insert(key.clone(), value.clone());
        }
    }
    None
}

/// Gives `after` each working of `before` that it lacks.
fn copy_workings(before: &Voucher, after: &mut Voucher) {
    for (key, value) in before.rare.extra.iter().filter(|(k, _)| is_working(k)) {
        if !after.rare.extra.contains_key(key) {
            after.rare.extra.insert(key.clone(), value.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "test code: rule B2 lets tests unwrap and panic"
    )]

    use ledgerly_core::{Gstin, StateCode};
    use ledgerly_model::party_registration::PartyRegistration;
    use ledgerly_model::{Address, PartyDetails, RegistrationType};
    use time::macros::date;

    use super::{party, registration_note};

    // derived: the party registered on 15 October, entered here as a dated change. An export with a
    // State and no number says nothing of that, so the change and its GSTIN stay and are named; one
    // with another GSTIN is new data and is taken, with nothing to say.
    #[test]
    fn a_dated_registration_outlives_an_export_with_no_number() {
        let gstin = |text: &str| Gstin::parse(text).unwrap();
        let undated = |registration, gstin| PartyDetails {
            registration,
            gstin,
            pan: None,
            state: StateCode::new(29).ok(),
            address: Address::default(),
            price_level: None,
            uin: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        };
        let mut held = undated(RegistrationType::Unregistered, None);
        held.registration_changes = vec![PartyRegistration {
            from: date!(2026 - 10 - 15),
            registration: RegistrationType::Regular,
            gstin: Some(gstin("29ABCDE1234F1ZW")),
            uin: None,
            state: held.state,
            address: None,
        }];
        let silent = undated(RegistrationType::Unregistered, None);
        assert_eq!(party(&held, silent.clone()), held);
        let said = registration_note(&held, &silent).unwrap();
        assert!(said.contains("29ABCDE1234F1ZW"), "{said}");

        let other = undated(
            RegistrationType::Composition,
            Some(gstin("29ABCDE1234F1ZW")),
        );
        assert_eq!(registration_note(&held, &other), None);
        let taken = party(&held, other.clone());
        assert_eq!(taken.registration, RegistrationType::Composition);
        assert_eq!(taken.gstin, other.gstin);
    }
}
