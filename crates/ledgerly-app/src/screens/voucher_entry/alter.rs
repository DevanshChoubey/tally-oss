//! Altering a saved voucher on the entry screen (round s32, mock state `journal.alter`).
//!
//! The product opens a voucher from the Day Book or the last level of a report with Enter
//! ("Press Enter to open the transaction", <https://help.tallysolutions.com/day-book-tally/>, read
//! 2026-12-06) in alteration mode ("Open such master or voucher in alteration mode",
//! <https://help.tallysolutions.com/edit-log-for-masters-transactions/>, read 2026-12-06), and
//! Ctrl+A saves it; Ctrl+Enter opens a voucher for display
//! (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-11-21). The type
//! of a saved voucher does not change (the engine's own rule, `alter_voucher_with`).
//!
//! The screen edits what its draft holds: the date, the Optional or Post-Dated mark (round s110),
//! the narration and the lines with their bill
//! references and cost centres. Everything else is kept from the stored voucher: id, number,
//! series, party, references, the bank date and favouring of each line whose ledger stays
//! in place (the transaction type, Inst No. and Inst date are in the draft),
//! and the order of the lines. Saving an untouched voucher gives back the stored voucher exactly,
//! so the engine records no change.
//!
//! A voucher whose content the draft cannot hold is not opened here; [`alterable`] says why and
//! the voucher opens for display instead. Nothing is guessed: a voucher that would lose or change
//! anything on an untouched save is refused.

use ledgerly_core::{DrCr, Outcome, Paise};
use ledgerly_model::{
    BillAllocation, BillRefKind, Books, ForexAmount, ForexTarget, LedgerLine, LineForex, Masters,
    TaxLedgerKind, Voucher, VoucherMode, VoucherStatus,
};

use super::cost::CostDraft;
use super::date::format_entry_date;
use super::draft::{BankText, BillDraft, DraftRow, LedgerRef, VoucherDraft, mode_label};
use super::kind::EntryKind;
use super::refs::RefDraft;
use crate::screens::gstin_choice::GstinChoice;

/// What the refusals of [`alterable`] are for.
const WHAT: &str = "altering this voucher on the entry screen";

/// Where the voucher given to [`alterable`] comes from, which decides what a line on a TDS or TCS
/// ledger is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftSource {
    /// The voucher as stored: the line may be one saving added, which the draft would post twice.
    Stored,
    /// The voucher as typed, from [`ledgerly_api::Api::tax_at_source_alteration`]: the engine took
    /// out every line it added and found that saving the rest gives the stored voucher back, so a
    /// line still there is an ordinary line (an imported voucher, or a journal typed on the ledger).
    Engine,
}

/// The draft of stored voucher `v` of entry kind `kind`, or why the entry screen cannot alter it.
#[must_use]
pub fn alterable(
    v: &Voucher,
    kind: EntryKind,
    books: &Books,
    source: DraftSource,
) -> Outcome<VoucherDraft> {
    let masters = &books.masters;
    let duty = match source {
        DraftSource::Stored => duty_line_refusal(v, masters),
        DraftSource::Engine => None,
    };
    if let Some(why) = refusal(v, kind, masters).or(duty) {
        return Outcome::unsupported(WHAT, why);
    }
    let account_side = match kind {
        EntryKind::Payment => Some(DrCr::Cr),
        EntryKind::Receipt => Some(DrCr::Dr),
        EntryKind::Contra
        | EntryKind::Journal
        | EntryKind::Memorandum
        | EntryKind::ReversingJournal => None,
    };
    let mut rows = Vec::new();
    let mut mode_text = String::new();
    let mut inst_no_text = String::new();
    let mut inst_date_text = String::new();
    // A payment or receipt with more than one line on its paying side opens in double entry
    // mode, each ledger its own line (round s34).
    let double_entry = account_side.is_some_and(|side| {
        v.ledger_lines
            .iter()
            .filter(|l| l.amount.side == side)
            .count()
            != 1
    });
    if let Some(side) = account_side.filter(|_| !double_entry) {
        let Some(account) = v.ledger_lines.iter().find(|l| l.amount.side == side) else {
            return Outcome::unsupported(WHAT, "the voucher has no cash or bank account line");
        };
        if let Some(bank) = &account.rare.bank {
            let text = bank_text(bank);
            mode_text = text.mode;
            inst_no_text = text.inst_no;
            inst_date_text = text.inst_date;
        }
        let at = v
            .ledger_lines
            .iter()
            .position(|l| std::ptr::eq(l, account))
            .unwrap_or(0);
        let mut row = row_of(account, masters, (v, at));
        // The account's bank details are typed in the head.
        row.bank = BankText::default();
        // The account's amount is the total of the lines; it is never typed.
        row.amount_text.clear();
        rows.push(row);
        rows.extend(
            v.ledger_lines
                .iter()
                .enumerate()
                .filter(|(_, l)| l.amount.side != side)
                .map(|(i, l)| row_of(l, masters, (v, i))),
        );
    } else {
        rows.extend(
            v.ledger_lines
                .iter()
                .enumerate()
                .map(|(i, l)| row_of(l, masters, (v, i))),
        );
    }
    Outcome::Value(VoucherDraft {
        type_id: v.type_id,
        kind,
        date_text: format_entry_date(v.date),
        narration: v.narration.to_string(),
        rows,
        mode_text,
        inst_no_text,
        inst_date_text,
        double_entry,
        // An altered voucher keeps its stored number (round s38: the box is for new vouchers).
        number_text: String::new(),
        number_prefill: None,
        registration: GstinChoice::recorded(&books.company, v),
        status: v.status,
    })
}

/// Whether stored voucher `v` carries TDS or TCS: a working saving stored on it, or a line on a
/// TDS or TCS ledger. Such a voucher opens for alteration as it was typed, from
/// [`ledgerly_api::Api::tax_at_source_alteration`] (round s33).
#[must_use]
pub fn carries_tax_at_source(v: &Voucher, masters: &Masters) -> bool {
    v.rare
        .extra
        .contains_key(ledgerly_api::tds::voucher::TDS_WORKING_KEY)
        || v.rare
            .extra
            .contains_key(ledgerly_api::tds::voucher::TCS_WORKING_KEY)
        || v.ledger_lines.iter().any(|l| {
            masters
                .ledgers
                .get(&l.ledger)
                .and_then(|m| m.tax.as_ref())
                .is_some_and(|t| matches!(t.kind, TaxLedgerKind::Tds | TaxLedgerKind::Tcs))
        })
}

/// The stored bank details as the draft types them.
fn bank_text(bank: &ledgerly_model::BankAllocation) -> BankText {
    BankText {
        mode: mode_label(bank.instrument).to_owned(),
        inst_no: bank.instrument_number.clone().unwrap_or_default(),
        inst_date: bank
            .instrument_date
            .map_or_else(String::new, format_entry_date),
    }
}

/// Why stored voucher `v` cannot be drafted as it is: a voucher with TDS or TCS opens as it was
/// typed ([`carries_tax_at_source`], round s33), since the draft would post a duty line twice.
fn duty_line_refusal(v: &Voucher, masters: &Masters) -> Option<String> {
    v.ledger_lines
        .iter()
        .filter_map(|l| masters.ledgers.get(&l.ledger))
        .find(|l| {
            l.tax
                .as_ref()
                .is_some_and(|t| matches!(t.kind, TaxLedgerKind::Tds | TaxLedgerKind::Tcs))
        })
        .map(|l| {
            format!(
                "the voucher has a line on '{}', a tax deducted or collected at source that saving works out; open it from the day book or a report so the engine takes the line out first",
                l.name
            )
        })
}

/// Why `v` cannot be altered on the entry screen, if it cannot.
fn refusal(v: &Voucher, kind: EntryKind, masters: &Masters) -> Option<String> {
    let simple = [
        (
            v.status == VoucherStatus::Cancelled,
            "a cancelled voucher keeps its number and no amounts; it cannot be altered",
        ),
        // A journal or other accounting voucher saved with an invoice mode (the TDS sample's
        // bills) holds nothing the entry screen does not, and keeps its mode as saved (round
        // s34); one with a party or a place of supply carries invoice details the screen does
        // not show.
        (
            v.mode != VoucherMode::AsVoucher
                && (v.party.is_some() || v.place_of_supply.is_some() || v.reference.is_some()),
            "the voucher was entered as an invoice with a party, place of supply or reference, which the entry screen does not show",
        ),
        (
            !v.inventory_lines.is_empty(),
            "the voucher has stock lines, which the entry screen does not hold",
        ),
        (
            v.gst.is_some(),
            "the voucher carries GST details worked out from its lines",
        ),
        (
            v.rare.forex.iter().any(|f| f.amount.is_adjustment()),
            "the voucher is a forex gain or loss adjustment, whose amounts the engine works out; it is entered again in its voucher class, not altered line by line",
        ),
        (
            v.rare
                .forex
                .iter()
                .any(|f| matches!(f.target, ForexTarget::Item(_))),
            "the voucher has a stock line in a foreign currency, which the entry screen does not hold",
        ),
        (
            !v.rare.additional_costs.is_empty(),
            "the voucher carries additional costs",
        ),
        (
            // The input credit adjustment marks (round s93) are kept as saved: the draft edits the
            // date, narration and lines, and the marks stay on the stored voucher.
            // The tags an import keeps that carry no fact (round s110) are kept as saved too.
            v.rare.extra.iter().any(|(k, value)| {
                !crate::screens::source_tags::is_harmless(k, value)
                    && k != ledgerly_api::ITC_ADJUSTMENT_KEY
                    && k != ledgerly_api::ITC_ADJUSTMENT_REASON_KEY
                    && !ledgerly_api::ADVANCE_KEYS.contains(&k.as_str())
                    && k != ledgerly_api::tds::voucher::ADVANCE_TDS_KEY
                    && k != ledgerly_api::tds::voucher::ADVANCE_REPAID_KEY
            }),
            "the voucher carries details another screen made (payroll, tax or import), which the entry screen does not show",
        ),
    ];
    if let Some((_, why)) = simple.iter().find(|(refused, _)| *refused) {
        return Some((*why).to_owned());
    }
    for line in &v.ledger_lines {
        let Some(ledger) = masters.ledgers.get(&line.ledger) else {
            return Some(format!(
                "a line names ledger {}, which is not in the books",
                line.ledger.0
            ));
        };
        if line.rare.ineligible_itc.is_some() {
            return Some("a line carries ineligible input tax credit".to_owned());
        }
        // Each part opens with its category (round s33); one not in the masters cannot be shown.
        if line
            .cost
            .iter()
            .any(|c| !masters.cost_categories.contains_key(&c.category))
        {
            return Some(format!(
                "a line of '{}' is allocated to a cost category that is not in the books",
                ledger.name
            ));
        }
    }
    account_refusal(v, kind)
}

/// Why a payment or receipt cannot be altered for the shape of its paying side: it needs a line
/// on the account's side. More than one opens in double entry mode (round s34).
fn account_refusal(v: &Voucher, kind: EntryKind) -> Option<String> {
    let side = match kind {
        EntryKind::Payment => DrCr::Cr,
        EntryKind::Receipt => DrCr::Dr,
        EntryKind::Contra
        | EntryKind::Journal
        | EntryKind::Memorandum
        | EntryKind::ReversingJournal => return None,
    };
    (!v.ledger_lines.iter().any(|l| l.amount.side == side))
        .then(|| "the voucher has no cash or bank account line".to_owned())
}

/// A foreign amount as it is typed on a new voucher: the symbol, the amount and the rate
/// (`$500 @ 82`, `forex.rs`), or `None` when its currency is not in the masters.
pub(crate) fn forex_text(masters: &Masters, amount: &ForexAmount) -> Option<String> {
    let currency = masters.currencies.get(&amount.currency)?;
    Some(format!(
        "{}{} @ {}",
        currency.symbol,
        amount.amount.normalize(),
        amount.rate.0.normalize()
    ))
}

/// The foreign amount of `target` on `v` as typed, if it has one.
fn typed_forex(v: &Voucher, masters: &Masters, target: ForexTarget) -> Option<String> {
    let amount = v.forex_for(target)?;
    let text = forex_text(masters, amount)?;
    // A line whose rupee value was typed over opens with it (round s111).
    let altered = match target {
        ForexTarget::Line(i) => v
            .ledger_lines
            .get(usize::try_from(i).ok()?)
            .map(|line| line.amount.amount)
            .filter(|value| {
                !matches!(ledgerly_model::base_value(amount.amount, amount.rate),
                    Outcome::Value(worth) if worth == *value)
            }),
        ForexTarget::Bill(..) | ForexTarget::Item(_) => None,
    };
    Some(match altered {
        Some(value) if !amount.is_adjustment() => format!("{text} = {}", value.to_rupees()),
        Some(_) | None => text,
    })
}

/// The draft row of stored line `l`, the line at `at` of voucher `v` (round s33: a foreign amount
/// on it or its bills opens as typed).
fn row_of(l: &LedgerLine, masters: &Masters, (v, at): (&Voucher, usize)) -> DraftRow {
    let line_at = u32::try_from(at).ok();
    let mut row = DraftRow::empty(l.amount.side);
    row.ledger = Some(LedgerRef::Chosen(l.ledger));
    row.ledger_text = masters
        .ledgers
        .get(&l.ledger)
        .map_or_else(String::new, |m| m.name.clone());
    row.amount_text = line_at
        .and_then(|i| typed_forex(v, masters, ForexTarget::Line(i)))
        .unwrap_or_else(|| plain(l.amount.amount));
    // The draft types bank details only on a bank ledger; one stored on any other ledger is kept
    // as stored by [`merged`], which keeps the bank details of a line the draft gives none.
    let bank_ledger = masters
        .ledgers
        .get(&l.ledger)
        .is_some_and(|m| m.bank.is_some());
    if let Some(bank) = l.rare.bank.as_ref().filter(|_| bank_ledger) {
        row.bank = bank_text(bank);
    }
    if !l.bills.is_empty() {
        row.bills_done = true;
        let whole_on_account = l.bills.len() == 1
            && l.bills.iter().all(|b| {
                b.kind == BillRefKind::OnAccount && b.amount == l.amount && b.name.is_empty()
            });
        if !whole_on_account {
            for (j, b) in l.bills.iter().enumerate() {
                let typed = line_at
                    .zip(u32::try_from(j).ok())
                    .and_then(|(i, j)| typed_forex(v, masters, ForexTarget::Bill(i, j)));
                push_bill(&mut row, b, typed);
            }
        }
    }
    // The cost allocation as saved is the accepted one, none included: the engine took the
    // voucher so, and an untouched save gives it back (round s34; PY/0305 of the cost centres
    // sample has a cost-centre ledger saved without centres).
    row.cost_done = true;
    if !l.cost.is_empty() {
        row.cost = l
            .cost
            .iter()
            .map(|c| CostDraft {
                category: Some(c.category),
                centre_text: masters
                    .cost_centres
                    .get(&c.centre)
                    .map_or_else(String::new, |m| m.name.clone()),
                amount_text: plain(c.amount),
            })
            .collect();
    }
    row
}

/// Puts stored bill reference `b` on `row`: an Agst Ref as a part against its open bill, any
/// other as a reference typed by hand. `typed` is its foreign amount as typed, when it has one.
fn push_bill(row: &mut DraftRow, b: &BillAllocation, typed: Option<String>) {
    let amount_text = typed.unwrap_or_else(|| plain(b.amount.amount));
    match b.kind {
        BillRefKind::Against => row.bills.push(BillDraft {
            name: b.name.clone(),
            amount_text,
        }),
        BillRefKind::New | BillRefKind::Advance | BillRefKind::OnAccount => {
            let kind_text = match b.kind {
                BillRefKind::New => "New Ref",
                BillRefKind::Advance => "Advance",
                BillRefKind::OnAccount | BillRefKind::Against => "On Account",
            };
            let due_text = match (b.due_date, b.credit_days) {
                (Some(d), _) => format_entry_date(d),
                (None, Some(days)) => format!("{days} days"),
                (None, None) => String::new(),
            };
            row.refs.push(RefDraft {
                kind_text: kind_text.to_owned(),
                name: b.name.clone(),
                amount_text,
                due_text,
            });
        }
    }
}

/// `amount` as the amount field reads it back: rupees and two places, no grouping.
pub(super) fn plain(amount: Paise) -> String {
    let abs = amount.get().unsigned_abs();
    let sign = if amount.is_negative() { "-" } else { "" };
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

/// The voucher to send for an alteration of `stored`, from what the draft built: the draft's date,
/// mark, narration and lines, everything else as stored. Lines keep the stored order where their ledger
/// and side are unchanged, and the stored bank date and favouring where the ledger in that place
/// is the same; a line's bill references keep their stored order when they
/// are the same references.
#[must_use]
pub fn merged(stored: &Voucher, built: Voucher) -> Voucher {
    let mut out = stored.clone();
    out.date = built.date;
    out.status = built.status;
    out.narration = built.narration;
    if built.rare.gst_registration.is_some()
        && out.rare.gst_registration != built.rare.gst_registration
    {
        out.rare
            .gst_registration
            .clone_from(&built.rare.gst_registration);
    }
    let (mut lines, from) = in_stored_order(&stored.ledger_lines, built.ledger_lines.into_vec());
    // Where each of the draft's bills went, line by line in the new order: a line whose bills are
    // the stored ones takes them in the stored order.
    let mut bill_places: Vec<Option<Vec<usize>>> = vec![None; lines.len()];
    for (i, line) in lines.iter_mut().enumerate() {
        let Some(before) = stored.ledger_lines.get(i) else {
            continue;
        };
        if before.ledger != line.ledger {
            continue;
        }
        match (line.rare.bank_mut(), &before.rare.bank) {
            // A line the draft gives no bank details (its ledger is not a bank account) keeps
            // the stored ones.
            (None, Some(_)) => line.rare.bank.clone_from(&before.rare.bank),
            // The transaction type, Inst No. and Inst date are the draft's; the bank date and the
            // favouring, which the screen does not edit, stay. The product asks Retain or Remove
            // only when the amount or instrument number changes
            // (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06), which
            // [`reconciled_change`] finds.
            (Some(now), Some(then)) => {
                now.bank_date = then.bank_date;
                now.favouring.clone_from(&then.favouring);
            }
            (Some(_) | None, None) => {}
        }
        if same_items(&line.bills, &before.bills) {
            if let Some(slot) = bill_places.get_mut(i) {
                *slot = Some(places(&line.bills, &before.bills));
            }
            line.bills.clone_from(&before.bills);
        }
        if same_items(&line.cost, &before.cost) {
            line.cost.clone_from(&before.cost);
        }
    }
    out.ledger_lines = lines.into();
    out.rare.forex =
        forex_in_order(&stored.rare.forex, &built.rare.forex, &from, &bill_places).into();
    out
}

/// The draft's foreign amounts `built` with their targets moved to the lines' new places: `from`
/// gives, for each line in the new order, the draft line it came from, and `bill_places` where each
/// of a line's draft bills went. Amounts that are the stored ones keep the stored order (round
/// s33).
fn forex_in_order(
    stored: &[LineForex],
    built: &[LineForex],
    from: &[usize],
    bill_places: &[Option<Vec<usize>>],
) -> Vec<LineForex> {
    let new_line = |old: u32| -> Option<usize> {
        let old = usize::try_from(old).ok()?;
        from.iter().position(|&f| f == old)
    };
    let moved: Vec<LineForex> = built
        .iter()
        .map(|f| {
            let target = match f.target {
                ForexTarget::Line(l) => new_line(l)
                    .and_then(|n| u32::try_from(n).ok())
                    .map_or(f.target, ForexTarget::Line),
                ForexTarget::Bill(l, b) => new_line(l).map_or(f.target, |n| {
                    let bill = bill_places
                        .get(n)
                        .and_then(Option::as_ref)
                        .and_then(|p| p.get(usize::try_from(b).ok()?).copied())
                        .and_then(|k| u32::try_from(k).ok())
                        .unwrap_or(b);
                    u32::try_from(n).map_or(f.target, |n| ForexTarget::Bill(n, bill))
                }),
                ForexTarget::Item(_) => f.target,
            };
            LineForex {
                target,
                amount: f.amount,
            }
        })
        .collect();
    if same_items(&moved, stored) {
        stored.to_vec()
    } else {
        moved
    }
}

/// For each item of `a`, the position of an equal item of `b`, each used once (`a` and `b` hold
/// the same items, [`same_items`]).
fn places<T: PartialEq>(a: &[T], b: &[T]) -> Vec<usize> {
    let mut used = vec![false; b.len()];
    a.iter()
        .enumerate()
        .map(|(j, x)| {
            let found = b
                .iter()
                .enumerate()
                .position(|(k, y)| !used.get(k).copied().unwrap_or(true) && x == y);
            match found {
                Some(k) => {
                    if let Some(u) = used.get_mut(k) {
                        *u = true;
                    }
                    k
                }
                None => j,
            }
        })
        .collect()
}

/// The answer to the question a save asks when an alteration changes a reconciled bank line
/// (mock `receipt.alter-reconciled`; help.tallysolutions.com/bank-status-during-voucher-entry/,
/// read 2026-12-06: R removes the bank date, A retains it, B goes back).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BankDateChoice {
    /// R: the voucher is saved with no bank date, so the bank reconciliation lists it as
    /// unreconciled again (a confirmed match is taken back with it).
    Remove,
    /// A: the bank date stays.
    Retain,
    /// Esc (the product's B): back to the voucher, nothing saved.
    Back,
}

/// The bank date of a line of `stored` whose line in `merged` changed its amount or instrument
/// number, or is gone: the change the product asks about on saving.
pub(super) fn reconciled_change(stored: &Voucher, merged: &Voucher) -> Option<ledgerly_core::Date> {
    stored.ledger_lines.iter().find_map(|before| {
        let then = before.rare.bank.as_ref()?;
        let date = then.bank_date?;
        let same = merged.ledger_lines.iter().any(|l| {
            l.ledger == before.ledger
                && l.amount == before.amount
                && l.rare
                    .bank
                    .as_ref()
                    .is_some_and(|b| b.instrument_number == then.instrument_number)
        });
        (!same).then_some(date)
    })
}

/// `merged` with the bank dates the answer asks for: none for Remove; for Retain (and Back,
/// which saves nothing), each line on a stored reconciled ledger keeps that line's bank date.
pub(super) fn with_bank_choice(
    stored: &Voucher,
    mut merged: Voucher,
    choice: BankDateChoice,
) -> Voucher {
    for line in &mut merged.ledger_lines {
        let Some(bank) = line.rare.bank_mut() else {
            continue;
        };
        bank.bank_date = match choice {
            BankDateChoice::Remove => None,
            BankDateChoice::Retain | BankDateChoice::Back => stored
                .ledger_lines
                .iter()
                .find(|b| b.ledger == line.ledger)
                .and_then(|b| b.rare.bank.as_ref())
                .and_then(|b| b.bank_date),
        };
    }
    merged
}

/// The first bank date of `stored` that `merged` no longer carries on a line of the same ledger.
///
/// The product, on saving an altered reconciled voucher, asks whether to retain or remove the
/// bank date (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06). The
/// entry screen does not ask yet, so an alteration that would drop a bank date (a new bank
/// ledger on the line, say) is refused rather than saved unreconciled.
pub(super) fn dropped_bank_date(stored: &Voucher, merged: &Voucher) -> Option<ledgerly_core::Date> {
    stored.ledger_lines.iter().find_map(|before| {
        let date = before.rare.bank.as_ref()?.bank_date?;
        let kept = merged.ledger_lines.iter().any(|l| {
            l.ledger == before.ledger
                && l.rare
                    .bank
                    .as_ref()
                    .is_some_and(|b| b.bank_date == Some(date))
        });
        (!kept).then_some(date)
    })
}

/// `built`, ordered like `stored`: each line goes to the place of the first stored line with its
/// ledger and side not yet taken; lines with no such stored line follow, in their own order. With
/// the lines comes, for each place, the position in `built` its line came from.
fn in_stored_order(stored: &[LedgerLine], built: Vec<LedgerLine>) -> (Vec<LedgerLine>, Vec<usize>) {
    let mut taken = vec![false; stored.len()];
    let mut keyed: Vec<(usize, usize, LedgerLine)> = built
        .into_iter()
        .enumerate()
        .map(|(k, line)| {
            let place = stored.iter().enumerate().position(|(i, s)| {
                !taken.get(i).copied().unwrap_or(true)
                    && s.ledger == line.ledger
                    && s.amount.side == line.amount.side
            });
            let key = match place {
                Some(i) => {
                    if let Some(t) = taken.get_mut(i) {
                        *t = true;
                    }
                    i
                }
                None => stored.len().saturating_add(k),
            };
            (key, k, line)
        })
        .collect();
    keyed.sort_by_key(|(key, _, _)| *key);
    keyed.into_iter().map(|(_, k, line)| (line, k)).unzip()
}

/// `true` when `a` and `b` hold the same items, in any order.
fn same_items<T: PartialEq>(a: &[T], b: &[T]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut used = vec![false; b.len()];
    a.iter().all(|x| {
        let found = b
            .iter()
            .enumerate()
            .position(|(i, y)| !used.get(i).copied().unwrap_or(true) && x == y);
        match found.and_then(|i| used.get_mut(i)) {
            Some(u) => {
                *u = true;
                true
            }
            None => false,
        }
    })
}
