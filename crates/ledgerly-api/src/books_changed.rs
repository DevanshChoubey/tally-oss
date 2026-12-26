//! Whether what changed in the books matters to a voucher that was worked out on them before
//! (round s110).
//!
//! A screen puts figures in a voucher (tax lines, TDS, stock amounts) that it worked out on the
//! books as they stood. Another program on the same file, or another computer, may save in between.
//! The voucher is then looked at again: [`Api::changed_since`] reads the events recorded after the
//! books it was worked out on, and says what in them its figures rest on. Nothing is said about a
//! change that has nothing to do with the voucher, so that one never stops a save.
//!
//! What a voucher's figures rest on:
//! - the masters it names, their groups, and the units, currencies and voucher classes they use;
//! - for a voucher with GST, every tax ledger of the company, since a new one may be the one to
//!   post to;
//! - the company's own record, and the settings its kind of voucher reads;
//! - for TDS and TCS, everything the engine reads: the tax is worked out twice, on the vouchers and
//!   settings as they were and as they are, and the two are compared;
//! - for a voucher summed from others (a tax payment, a salary payment, a reverse charge journal),
//!   the vouchers it can be summed from.

use std::collections::BTreeSet;
use std::fmt;

use ledgerly_core::{EventSeq, GroupId, LedgerId, Outcome, StockGroupId};
use ledgerly_model::{Books, Company, MasterSnapshot, Voucher};
use ledgerly_store::shared::Head;
use ledgerly_store::{AuditRecord, Event, Store};

use crate::error::ApiError;
use crate::facade::{Api, Cache};

/// Records read at a time.
const PAGE: usize = 1000;

/// What changed under a voucher after it was worked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BooksChange {
    /// The voucher itself: the one being altered was altered, cancelled or deleted.
    ThisVoucher,
    /// The master or the company's record being altered was itself altered or deleted; its name.
    ThisRecord(String),
    /// A master the figures rest on; its name.
    Master(String),
    /// The TDS or TCS comes out differently now.
    TaxAtSource,
    /// A voucher of the ones this voucher is summed from.
    OtherVoucher,
    /// The company's details.
    Company,
    /// A setting the figures rest on.
    Setting,
    /// The figures, worked out again, are not the ones shown.
    Figures,
    /// The books were replaced (a backup was restored).
    Replaced,
}

impl BooksChange {
    /// Whether saving again, after a look, is the way on. Not when the voucher itself changed: the
    /// draft holds the old one, and saving it would undo the other change.
    #[must_use]
    pub fn may_save_again(&self) -> bool {
        match self {
            Self::ThisVoucher | Self::ThisRecord(_) | Self::Replaced => false,
            Self::Master(_)
            | Self::TaxAtSource
            | Self::OtherVoucher
            | Self::Company
            | Self::Setting
            | Self::Figures => true,
        }
    }
}

impl fmt::Display for BooksChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self {
            Self::ThisVoucher => {
                return f.write_str(
                    "This voucher was changed after it was opened here. Nothing was saved. Open \
                     it again to see it as it is now.",
                );
            }
            Self::ThisRecord(name) => {
                return write!(
                    f,
                    "\"{name}\" was changed after it was opened here. Nothing was saved. Open it \
                     again to see it as it is now."
                );
            }
            Self::Replaced => {
                return f.write_str(
                    "The books of this company were replaced after this voucher was opened. \
                     Nothing was saved. Open the company again.",
                );
            }
            Self::Master(name) => format!("\"{name}\" was changed"),
            Self::TaxAtSource => "the TDS or TCS comes out differently now".to_owned(),
            Self::OtherVoucher => "a voucher its figures come from was saved".to_owned(),
            Self::Company => "the company's details were changed".to_owned(),
            Self::Setting => "a setting its figures rest on was changed".to_owned(),
            Self::Figures => "its figures come out differently now".to_owned(),
        };
        write!(
            f,
            "The books changed while this voucher was open: {what}. Nothing was saved. Check the \
             voucher and save it again."
        )
    }
}

impl Api {
    /// The newest record the books held here stand at.
    #[must_use]
    pub fn head(&self) -> Head {
        self.at
    }

    /// What changed after `since` that the figures of `voucher` rest on, as the books held now
    /// tell it; `None` when nothing did. Call it on the newest books ([`Api::catch_up`]).
    ///
    /// # Errors
    /// [`ApiError::Store`] when the log cannot be read, [`ApiError::Stale`] when the books cannot,
    /// and [`ApiError::BadSetting`] for a TDS or TCS role that cannot be read.
    pub fn changed_since(
        &mut self,
        since: Head,
        voucher: &Voucher,
    ) -> Result<Option<BooksChange>, ApiError> {
        if since == self.at {
            return Ok(None);
        }
        let Some(records) = self.records_since(since)? else {
            return Ok(Some(BooksChange::Replaced));
        };
        let books = match self.cached_books()? {
            Outcome::Value(books) => books,
            // Nothing is computed from such books: the save says so itself.
            Outcome::Unsupported(_) => return Ok(None),
        };
        let rests_on = RestsOn::of(voucher, books);
        for record in &records {
            if let Some(change) = rests_on.touched_by(&record.event) {
                return Ok(Some(change));
            }
        }
        if self.tax_at_source_differs(since, &records, voucher)? {
            return Ok(Some(BooksChange::TaxAtSource));
        }
        Ok(None)
    }

    /// The records after `since`; `None` when the log does not hold `since` itself.
    fn records_since(&self, since: Head) -> Result<Option<Vec<AuditRecord>>, ApiError> {
        let mut out = Vec::new();
        let mut from = since.seq.max(EventSeq(1));
        loop {
            let page = self.store().events(from, PAGE)?;
            let full = page.len() == PAGE;
            let next = page.last().and_then(|r| r.seq.0.checked_add(1));
            out.extend(page);
            match next.filter(|_| full) {
                Some(next) => from = EventSeq(next),
                None => break,
            }
        }
        if since.seq == EventSeq(0) {
            return Ok(Some(out));
        }
        let here = out
            .first()
            .is_some_and(|r| r.seq == since.seq && r.hash == since.hash);
        if !here {
            return Ok(None);
        }
        out.remove(0);
        Ok(Some(out))
    }

    /// Whether the TDS and TCS of `voucher` come out differently on the vouchers and settings as
    /// they stood at `since`. The masters it names have not changed ([`RestsOn`] looked first).
    fn tax_at_source_differs(
        &mut self,
        since: Head,
        records: &[AuditRecord],
        voucher: &Voucher,
    ) -> Result<bool, ApiError> {
        let (mut vouchers, mut roles) = (false, false);
        for record in records {
            match &record.event {
                Event::VoucherPosted(_)
                | Event::VoucherAltered { .. }
                | Event::VoucherCancelled { .. }
                | Event::VoucherDeleted { .. } => vouchers = true,
                Event::SettingChanged { key, .. } => roles |= is_tax_at_source(key),
                Event::MasterCreated(_)
                | Event::MasterAltered { .. }
                | Event::MasterDeleted(_)
                | Event::PeriodLocked { .. }
                | Event::StatementImported(_)
                | Event::MatchConfirmed(_)
                | Event::MatchRemoved(_)
                | Event::AiProposalRecorded(_)
                | Event::BankStatementStored { .. }
                | Event::Gstr2bImported { .. }
                | Event::ImsActionRecorded { .. }
                | Event::Gstr3bFiled { .. }
                | Event::DuplicateDismissed { .. }
                | Event::AiActivityRecorded(_)
                | Event::EDocRecorded(_) => {}
            }
        }
        // A company whose ledgers have no part in TDS or TCS has none to compare.
        let used = || -> Result<bool, ApiError> {
            Ok(!self.tds_ledger_roles()?.is_empty() || !self.tcs_ledger_roles()?.is_empty())
        };
        if !(roles || (vouchers && used()?)) {
            return Ok(false);
        }
        let now = self.apply_tax_at_source_altered(voucher.clone());
        let before = self.tax_at_source_as_of(since, records, voucher);
        Ok(match (before, now) {
            (Ok(before), Ok(now)) => before != now,
            (Err(before), Err(now)) => before.to_string() != now.to_string(),
            (Ok(_), Err(_)) | (Err(_), Ok(_)) => true,
        })
    }

    /// The TDS and TCS of `voucher` with the vouchers and settings of `since`. The books held are
    /// put aside for it and put back.
    fn tax_at_source_as_of(
        &mut self,
        since: Head,
        records: &[AuditRecord],
        voucher: &Voucher,
    ) -> Result<Outcome<Voucher>, ApiError> {
        let Cache::Ready(held) = &self.cache else {
            return Err(ApiError::Stale);
        };
        let mut before = held.clone();
        take_back(&mut before, records);
        let kept = self.put_aside(Cache::Ready(before), since.seq);
        let worked = self.apply_tax_at_source_altered(voucher.clone());
        self.put_back(kept);
        worked
    }

    /// Works a voucher out again on the newest books before it is posted: `work` drafts it. The
    /// draft is given when it is the one `shown` on the screen, whatever its id and number; with
    /// none shown, when it is what the books held here gave.
    ///
    /// # Errors
    /// [`ApiError::BooksChanged`] when it comes out differently; the errors of [`Api::catch_up`]
    /// and of `work`.
    pub fn draft_on_newest<E: From<ApiError>>(
        &mut self,
        shown: Option<&Voucher>,
        work: impl Fn(&Api) -> Result<Voucher, E>,
    ) -> Result<Voucher, E> {
        let held = match shown {
            Some(shown) => Ok(shown.clone()),
            None => work(self),
        };
        let changed = self.catch_up()?;
        let now = work(self)?;
        let same = match held {
            Ok(held) => same_figures(&held, &now),
            // It could not be drafted before: what comes out now was never shown.
            Err(_) => !changed,
        };
        if same {
            Ok(now)
        } else {
            Err(ApiError::BooksChanged(BooksChange::Figures).into())
        }
    }
}

/// Whether `a` and `b` post the same figures: everything but the id, the number and the narration.
fn same_figures(a: &Voucher, b: &Voucher) -> bool {
    a.type_id == b.type_id
        && a.date == b.date
        && a.party == b.party
        && a.ledger_lines == b.ledger_lines
        && a.inventory_lines == b.inventory_lines
        && a.gst == b.gst
        && a.rare == b.rare
}

/// Takes the voucher changes of `records` back out of `books`, the newest first. Only the
/// vouchers: the postings made from them stay, and the TDS and TCS workings read none.
fn take_back(books: &mut Books, records: &[AuditRecord]) {
    for record in records.iter().rev() {
        match &record.event {
            Event::VoucherPosted(v) => {
                books.vouchers.remove(&v.id);
            }
            Event::VoucherAltered { before, .. }
            | Event::VoucherCancelled { before }
            | Event::VoucherDeleted { before } => {
                books.vouchers.insert(before.id, before.clone());
            }
            Event::MasterCreated(_)
            | Event::MasterAltered { .. }
            | Event::MasterDeleted(_)
            | Event::SettingChanged { .. }
            | Event::PeriodLocked { .. }
            | Event::StatementImported(_)
            | Event::MatchConfirmed(_)
            | Event::MatchRemoved(_)
            | Event::AiProposalRecorded(_)
            | Event::BankStatementStored { .. }
            | Event::Gstr2bImported { .. }
            | Event::ImsActionRecorded { .. }
            | Event::Gstr3bFiled { .. }
            | Event::DuplicateDismissed { .. }
            | Event::AiActivityRecorded(_)
            | Event::EDocRecorded(_) => {}
        }
    }
}

/// Whether two company records differ in the keyboard preset alone, which no figure rests on. A
/// record that cannot be read is taken to differ in more.
fn only_keys_changed(before: &str, after: &str) -> bool {
    let read = |text: &str| -> Option<Company> {
        let mut company: Company = serde_json::from_str(text).ok()?;
        company.keyboard_preset = None;
        Some(company)
    };
    read(before)
        .zip(read(after))
        .is_some_and(|(before, after)| before == after)
}

fn is_tax_at_source(key: &str) -> bool {
    key.starts_with("tds.") || key.starts_with("tcs.")
}

/// Settings no voucher takes a figure from. Any other setting is taken to matter, so that one
/// added later stops a save rather than passing unseen.
const NO_FIGURES: [&str; 29] = [
    "ai.",
    "app.version",
    "backup.",
    "bank.",
    "budget.",
    "cheque.",
    "cost_class.",
    "credit_limit.",
    "einvoice.",
    "file.repaired",
    "gst.composition_category",
    "gst.filing",
    "gst.pays_as_operator.",
    "gst.rule42.",
    "gstr1.",
    "gstr9.",
    "interest.",
    "msme.",
    "party_docs.",
    "print.",
    "rcm.",
    "rule.",
    "schedule3.",
    "scenario.",
    "security.",
    "sheetmap.",
    "stock.below_zero",
    "upi.",
    "user.",
];

/// What the figures of one voucher rest on.
struct RestsOn<'a> {
    voucher: &'a Voucher,
    ledgers: BTreeSet<LedgerId>,
    groups: BTreeSet<GroupId>,
    stock_groups: BTreeSet<StockGroupId>,
    /// It carries GST.
    gst: bool,
    /// It holds a foreign currency amount.
    forex: bool,
    /// It is summed from other vouchers: a tax or salary payment, a reverse charge or input
    /// credit journal, a tax on an advance.
    summed: bool,
}

/// The ledgers `v` names.
fn ledgers_of(v: &Voucher) -> BTreeSet<LedgerId> {
    v.ledger_lines
        .iter()
        .map(|l| l.ledger)
        .chain(v.inventory_lines.iter().filter_map(|l| l.ledger))
        .chain(v.rare.additional_costs.iter().map(|c| c.ledger))
        .chain(v.party)
        .collect()
}

/// Whether `v` carries an extra field whose name starts with `prefix`.
fn carries(v: &Voucher, prefix: &str) -> bool {
    v.rare.extra.keys().any(|key| key.starts_with(prefix))
}

impl<'a> RestsOn<'a> {
    fn of(voucher: &'a Voucher, books: &Books) -> Self {
        let ledgers = ledgers_of(voucher);
        let mut groups = BTreeSet::new();
        for ledger in &ledgers {
            let mut at = books.masters.ledgers.get(ledger).and_then(|l| l.group);
            while let Some(id) = at.filter(|id| groups.insert(*id)) {
                at = books.masters.groups.get(&id).and_then(|g| g.parent);
            }
        }
        let mut stock_groups = BTreeSet::new();
        for line in &voucher.inventory_lines {
            let item = books.masters.stock_items.get(&line.item);
            let mut at = item.and_then(|i| i.group);
            while let Some(id) = at.filter(|id| stock_groups.insert(*id)) {
                at = books.masters.stock_groups.get(&id).and_then(|g| g.parent);
            }
        }
        let gst_sum = carries(voucher, "gst.");
        Self {
            ledgers,
            groups,
            stock_groups,
            gst: voucher.gst.is_some() || gst_sum,
            forex: !voucher.rare.forex.is_empty(),
            summed: gst_sum
                || carries(voucher, "payroll.")
                || carries(voucher, crate::tds::payment::CHALLAN_KEY),
            voucher,
        }
    }

    /// What `event` changed of it, if anything.
    fn touched_by(&self, event: &Event) -> Option<BooksChange> {
        match event {
            Event::MasterCreated(new) => self.by_new_master(new),
            Event::MasterAltered { before, after } => self
                .by_altered_master(before)
                .or_else(|| self.by_altered_master(after)),
            Event::VoucherPosted(v) => self.by_voucher(v, v),
            Event::VoucherAltered { before, after } => self.by_voucher(before, after),
            Event::VoucherCancelled { before } | Event::VoucherDeleted { before } => {
                self.by_voucher(before, before)
            }
            Event::SettingChanged { key, before, after } => self.by_setting(key, before, after),
            // A deleted master the voucher names is refused by the engine, by name; the lock date
            // is checked at every save; the rest are records about statements, returns, documents
            // and the assistant.
            Event::MasterDeleted(_)
            | Event::PeriodLocked { .. }
            | Event::StatementImported(_)
            | Event::MatchConfirmed(_)
            | Event::MatchRemoved(_)
            | Event::AiProposalRecorded(_)
            | Event::BankStatementStored { .. }
            | Event::Gstr2bImported { .. }
            | Event::ImsActionRecorded { .. }
            | Event::Gstr3bFiled { .. }
            | Event::DuplicateDismissed { .. }
            | Event::AiActivityRecorded(_)
            | Event::EDocRecorded(_) => None,
        }
    }

    /// A new master changes figures only where the engine looks for one that fits: a tax ledger.
    /// The records kept under a master's own id are looked at as alterations of it.
    fn by_new_master(&self, new: &MasterSnapshot) -> Option<BooksChange> {
        match new {
            MasterSnapshot::Ledger(l) => {
                (self.gst && l.tax.is_some()).then(|| BooksChange::Master(l.name.clone()))
            }
            MasterSnapshot::LedgerCurrency(_)
            | MasterSnapshot::OpeningBills(_)
            | MasterSnapshot::VoucherClasses(_) => self.by_altered_master(new),
            MasterSnapshot::Group(_)
            | MasterSnapshot::VoucherType(_)
            | MasterSnapshot::Unit(_)
            | MasterSnapshot::StockGroup(_)
            | MasterSnapshot::StockItem(_)
            | MasterSnapshot::Godown(_)
            | MasterSnapshot::Batch(_)
            | MasterSnapshot::CostCategory(_)
            | MasterSnapshot::CostCentre(_)
            | MasterSnapshot::Currency(_)
            | MasterSnapshot::CreditTerms(_) => None,
        }
    }

    fn by_altered_master(&self, master: &MasterSnapshot) -> Option<BooksChange> {
        let items = &self.voucher.inventory_lines;
        let named = |on: bool, name: &str| on.then(|| BooksChange::Master(name.to_owned()));
        match master {
            MasterSnapshot::Ledger(l) => named(
                self.ledgers.contains(&l.id) || (self.gst && l.tax.is_some()),
                &l.name,
            ),
            MasterSnapshot::Group(g) => named(self.groups.contains(&g.id), &g.name),
            MasterSnapshot::VoucherType(t) => named(self.voucher.type_id == t.id, &t.name),
            MasterSnapshot::Unit(u) => named(!items.is_empty(), &u.symbol),
            MasterSnapshot::StockGroup(g) => named(self.stock_groups.contains(&g.id), &g.name),
            MasterSnapshot::StockItem(i) => named(items.iter().any(|l| l.item == i.id), &i.name),
            MasterSnapshot::Currency(c) => named(self.forex, &c.formal_name),
            MasterSnapshot::LedgerCurrency(c) => self
                .ledgers
                .contains(&c.ledger)
                .then_some(BooksChange::Setting),
            MasterSnapshot::OpeningBills(b) => {
                (self.forex && self.ledgers.contains(&b.ledger)).then_some(BooksChange::Setting)
            }
            MasterSnapshot::VoucherClasses(c) => {
                (self.voucher.type_id == c.voucher_type).then_some(BooksChange::Setting)
            }
            // Where goods lie, what a line is allocated to, and the credit a party is given, which
            // every save checks for itself: no amount comes from them.
            MasterSnapshot::Godown(_)
            | MasterSnapshot::Batch(_)
            | MasterSnapshot::CostCategory(_)
            | MasterSnapshot::CostCentre(_)
            | MasterSnapshot::CreditTerms(_) => None,
        }
    }

    fn by_voucher(&self, before: &Voucher, after: &Voucher) -> Option<BooksChange> {
        if before.id == self.voucher.id {
            return Some(BooksChange::ThisVoucher);
        }
        let shares = |v: &Voucher| !self.ledgers.is_disjoint(&ledgers_of(v));
        // The GSTIN a voucher records decides whose return it is in (round s110).
        let has_gst = |v: &Voucher| {
            v.gst.is_some()
                || v.reverse_charge
                || v.rare.gst_registration.is_some()
                || carries(v, "gst.")
        };
        let summed_from = |v: &Voucher| {
            (self.summed && shares(v))
                || (carries(self.voucher, "gst.") && has_gst(v))
                || (carries(self.voucher, "payroll.") && carries(v, "payroll."))
                // A settled bill's rate of exchange decides the gain or loss.
                || (self.forex && !v.rare.forex.is_empty() && shares(v))
        };
        (summed_from(before) || summed_from(after)).then_some(BooksChange::OtherVoucher)
    }

    fn by_setting(&self, key: &str, before: &str, after: &str) -> Option<BooksChange> {
        if key == ledgerly_store::commit::COMPANY_RECORD_KEY {
            return (!only_keys_changed(before, after)).then_some(BooksChange::Company);
        }
        // Worked out and compared instead.
        if is_tax_at_source(key) || NO_FIGURES.iter().any(|quiet| key.starts_with(quiet)) {
            return None;
        }
        if key.starts_with("payroll.") {
            return carries(self.voucher, "payroll.").then_some(BooksChange::Setting);
        }
        // The answers of a return and the registration's cancellations: only a journal drafted from
        // a return reads them.
        if key.starts_with("gstr3b.") || key.starts_with("gst.cancellations.") {
            return carries(self.voucher, "gst.").then_some(BooksChange::Setting);
        }
        if key.starts_with("gst.") {
            return self.gst.then_some(BooksChange::Setting);
        }
        Some(BooksChange::Setting)
    }
}
