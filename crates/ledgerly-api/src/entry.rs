//! Groups, ledgers and vouchers written as JSON, saved together or not at all (round s111, `ledgerly
//! post`).
//!
//! Nothing is decided here that the screens decide elsewhere: a master or voucher becomes the same
//! [`Command`] a screen sends, planned by [`Api::plan_in`] with every check it runs, taxed at
//! source as a screen's save is, and committed through the same gates (security levels, credit
//! limits, stock). What is here reads the form ([`EntryFile`]), finds the ledgers by name and works
//! each entry out on books that hold the ones before it.
//!
//! # The form
//!
//! The form is Ledgerly's own. [`ENTRY_FORM`] shows it. An unknown field is refused, never skipped.
//! An amount is text in rupees with at most two decimals, read exactly to the paisa; a JSON number
//! is refused, because a program that writes one may already have rounded it.
//!
//! # What is refused
//!
//! - Stock lines, foreign currency, cost centres, payroll and a purchase under reverse charge: the
//!   form has no place for what those need. They are entered on their screens.
//! - A voucher that TDS or TCS changes: its lines are given, so the tax cannot be put on them. One
//!   that already carries the right tax lines is taken.
//! - A sale, purchase, credit note or debit note of a company with GST whose tax lines are not what
//!   the GST engine works out, or are left out when there is tax, or cannot be checked. One with no
//!   tax lines whose tax the engine cannot work out is posted as typed, as the voucher screen
//!   posts it, and named in [`EntriesSaved::notes`].
//! - A bill-wise ledger's line with no bill, and a bank ledger's line with no transaction type.
//! - A voucher that looks the same as one in the books, unless the caller says it is another one:
//!   the same file posted twice would otherwise double the books.

use ledgerly_core::{
    Date, DrCr, Gstin, Hsn, LedgerId, Outcome, Paise, Pan, SignedAmount, StateCode, VoucherId,
};
use ledgerly_engine::numbering::NumberIndex;
use ledgerly_model::{
    Address, BankAllocation, BankDetails, BaseVoucherKind, BillAllocation, BillRefKind,
    BillWiseConfig, Books, Group, GstClassification, InstrumentKind, Ledger, LedgerLine,
    LineRareFields, PartyDetails, RareFields, RegistrationType, TaxDetails, TaxLedgerKind, Voucher,
    VoucherMode, VoucherStatus,
};
use ledgerly_store::follow::{Followed, follow};
use ledgerly_store::{Event, StoreError};
use serde::Deserialize;

use crate::command::Command;
use crate::error::ApiError;
use crate::facade::{Api, Cache, Committed};
use crate::repeats::{Repeats, named};
use crate::sheet_import::{
    TRANSACTION_TYPES, parse_amount, parse_bill_type, parse_nature, parse_percent,
    parse_taxability, reverse_charge_refusal, taxable_rate,
};
use crate::voucher_gst::typed_tax_lines;

/// What a refusal says it was for.
const WHAT: &str = "saving the entries";

/// The form, by example. Every field after the first ones of each object may be left out.
pub const ENTRY_FORM: &str = r#"{
  "groups": [
    { "name": "City Customers", "under": "Sundry Debtors" }
  ],
  "ledgers": [
    {
      "name": "Office Rent", "under": "Indirect Expenses",
      "opening": "1500.00", "opening_side": "Dr"
    },
    {
      "name": "Asha Stores", "under": "City Customers",
      "bill_wise": true, "credit_days": 30,
      "party": {
        "registration": "regular", "gstin": "<GSTIN>", "pan": "<PAN>", "state": 27,
        "address": ["12 Market Road"], "pincode": "400001"
      }
    },
    {
      "name": "City Bank", "under": "Bank Accounts",
      "bank": {
        "account_number": "<number>", "ifsc": "<IFSC>", "bank_name": "City Bank", "branch": "Fort"
      }
    },
    { "name": "CGST", "under": "Duties & Taxes", "tax": { "kind": "cgst" } },
    {
      "name": "Sales 18%", "under": "Sales Accounts",
      "gst": { "taxability": "Taxable", "rate": "18", "hsn": "9983", "nature": "<nature>" }
    }
  ],
  "vouchers": [
    {
      "type": "Receipt", "date": "2026-05-04", "number": "<only for a type numbered by hand>",
      "party": "Asha Stores", "reference": "R-7", "reference_date": "2026-05-03",
      "place_of_supply": 27, "gstin": "<the company's GSTIN, when it has several>",
      "narration": "Part payment", "optional": false,
      "lines": [
        {
          "ledger": "City Bank", "side": "Dr", "amount": "1180.50",
          "bank": { "type": "NEFT", "number": "N123", "date": "2026-05-04" }
        },
        {
          "ledger": "Asha Stores", "side": "Cr", "amount": "1180.50",
          "bills": [
            { "type": "Agst Ref", "name": "INV-1", "amount": "1180.50" }
          ]
        }
      ]
    }
  ]
}

Amounts are text in rupees with at most two decimals; a JSON number is refused.
Dates are YYYY-MM-DD. States are GST state codes. Sides are Dr and Cr.
Ledgers and groups are found by their exact name; an entry may use one made above it.
Party registrations: regular, composition, unregistered, consumer.
Tax kinds: cgst, sgst, utgst, igst, cess, tds, tcs, other.
Bank types: Cheque, NEFT, RTGS, IMPS, UPI, Card, Other; "favouring" names a cheque's payee.
Bill types: New Ref, Agst Ref, Advance, On Account (no name); "due_date" or "credit_days" too
(a New Ref with neither takes the ledger's credit_days).
Taxability: Taxable (with a rate), Exempt, Nil Rated, Non-GST; "reverse_charge": true or false.
"#;

/// The groups, ledgers and vouchers of one file, saved in this order.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntryFile {
    #[serde(default)]
    groups: Vec<GroupEntry>,
    #[serde(default)]
    ledgers: Vec<LedgerEntry>,
    #[serde(default)]
    vouchers: Vec<VoucherEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupEntry {
    name: String,
    under: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct LedgerEntry {
    name: String,
    under: String,
    opening: Option<String>,
    opening_side: Option<Side>,
    #[serde(default)]
    bill_wise: bool,
    credit_days: Option<u32>,
    party: Option<PartyEntry>,
    bank: Option<BankEntry>,
    tax: Option<TaxEntry>,
    gst: Option<GstEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
enum Side {
    Dr,
    Cr,
}

impl Side {
    fn of(self, amount: Paise) -> SignedAmount {
        SignedAmount {
            amount,
            side: match self {
                Side::Dr => DrCr::Dr,
                Side::Cr => DrCr::Cr,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Registration {
    Regular,
    Composition,
    Unregistered,
    Consumer,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct PartyEntry {
    registration: Registration,
    gstin: Option<String>,
    pan: Option<String>,
    state: Option<u8>,
    #[serde(default)]
    address: Vec<String>,
    pincode: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct BankEntry {
    account_number: String,
    ifsc: String,
    bank_name: String,
    #[serde(default)]
    branch: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum TaxKind {
    Cgst,
    Sgst,
    Utgst,
    Igst,
    Cess,
    Tds,
    Tcs,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaxEntry {
    kind: TaxKind,
    rate: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct GstEntry {
    taxability: String,
    rate: Option<String>,
    hsn: Option<String>,
    nature: Option<String>,
    #[serde(default)]
    reverse_charge: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct VoucherEntry {
    #[serde(rename = "type")]
    kind: String,
    date: String,
    lines: Vec<LineEntry>,
    number: Option<String>,
    party: Option<String>,
    reference: Option<String>,
    reference_date: Option<String>,
    place_of_supply: Option<u8>,
    gstin: Option<String>,
    #[serde(default)]
    narration: String,
    #[serde(default)]
    optional: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct LineEntry {
    ledger: String,
    side: Side,
    amount: String,
    #[serde(default)]
    bills: Vec<BillEntry>,
    bank: Option<BankLineEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct BillEntry {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    name: String,
    amount: String,
    due_date: Option<String>,
    credit_days: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct BankLineEntry {
    #[serde(rename = "type")]
    kind: String,
    number: Option<String>,
    date: Option<String>,
    favouring: Option<String>,
}

/// What [`Api::save_entries`] saved.
#[derive(Debug, Clone)]
pub struct EntriesSaved {
    /// The names of the groups created, in order.
    pub groups: Vec<String>,
    /// The names of the ledgers created, in order.
    pub ledgers: Vec<String>,
    /// The vouchers as saved, in order, each with its id and number.
    pub vouchers: Vec<Voucher>,
    /// The vouchers saved with no GST worked out, and why.
    pub notes: Vec<String>,
}

impl EntryFile {
    /// Reads the form.
    ///
    /// # Errors
    /// What is wrong and where: an unknown or missing field, a value of the wrong kind, an empty
    /// file.
    pub fn parse(json: &str) -> Result<EntryFile, String> {
        let file: EntryFile = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if file.groups.is_empty() && file.ledgers.is_empty() && file.vouchers.is_empty() {
            return Err("it holds no group, ledger or voucher".to_owned());
        }
        Ok(file)
    }
}

impl Api {
    /// Creates the groups and ledgers of `file` and posts its vouchers, in one commit: all of them
    /// are saved or none. With `again`, a voucher that looks the same as one in the books is
    /// another one and is posted; without it, it is refused.
    ///
    /// `Unsupported` names the entry the checks do not take and why; nothing is written then.
    ///
    /// # Errors
    /// [`ApiError::Store`] with `StoreError::Moved` when another program saved first (nothing is
    /// written); [`ApiError::ReadOnly`], [`ApiError::AccessDenied`], [`ApiError::CreditLimit`] and
    /// the others of [`Api::execute`].
    pub fn save_entries(
        &mut self,
        file: &EntryFile,
        again: bool,
    ) -> Result<Outcome<EntriesSaved>, ApiError> {
        self.may_save()?;
        self.reload_if_stale()?;
        let books = match self.loaded_books()? {
            Outcome::Value(books) => books.clone(),
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        // The tax at source of a voucher rests on the ones before it, so the books held are for a
        // moment the ones the entries so far make.
        let kept = self.put_aside(Cache::Ready(Box::new(books.clone())), self.at.seq);
        let mut notes = Vec::new();
        let worked = self.work_out(file, books, again, &mut notes);
        self.put_back(kept);
        let events = match worked? {
            Ok(events) => events,
            Err(reason) => return Ok(Outcome::unsupported(WHAT, reason)),
        };
        let stood_at = self.at;
        let planned = |api: &Api| {
            // The ids and names were found on these books.
            if api.at == stood_at {
                Ok(Outcome::Value(events.clone()))
            } else {
                Err(StoreError::Moved.into())
            }
        };
        let events = match self.commit_planned(None, |_| Vec::new(), &[], planned)? {
            Outcome::Value(Committed::Saved(events, _)) => events,
            Outcome::Value(Committed::Nothing) => {
                return Ok(Outcome::unsupported(WHAT, "there was nothing to save"));
            }
            Outcome::Unsupported(u) => return Ok(Outcome::Unsupported(u)),
        };
        let vouchers = events
            .into_iter()
            .filter_map(|event| {
                if let Event::VoucherPosted(v) = event {
                    Some(v)
                } else {
                    None
                }
            })
            .collect();
        Ok(Outcome::Value(EntriesSaved {
            groups: file.groups.iter().map(|g| g.name.clone()).collect(),
            ledgers: file.ledgers.iter().map(|l| l.name.clone()).collect(),
            vouchers,
            notes,
        }))
    }

    /// The events of every entry, each worked out on the books the ones before it leave, or the
    /// first refusal.
    fn work_out(
        &mut self,
        file: &EntryFile,
        mut books: Books,
        again: bool,
        notes: &mut Vec<String>,
    ) -> Result<Result<Vec<Event>, String>, ApiError> {
        let mut repeats = if again {
            Repeats::none()
        } else {
            Repeats::of(&books, |_| true)
        };
        let mut all = Vec::new();
        for group in &file.groups {
            let at = format!("group '{}'", group.name);
            let command = group.command(&books);
            if let Err(why) = self.add(&mut books, &mut all, command)? {
                return Ok(Err(format!("{at}: {why}")));
            }
        }
        for ledger in &file.ledgers {
            let at = format!("ledger '{}'", ledger.name);
            let command = ledger.build(&books).map(Command::CreateLedger);
            if let Err(why) = self.add(&mut books, &mut all, command)? {
                return Ok(Err(format!("{at}: {why}")));
            }
        }
        for (n, entry) in file.vouchers.iter().enumerate() {
            let at = format!(
                "voucher {} ({} of {})",
                n.saturating_add(1),
                entry.kind,
                entry.date
            );
            let voucher = match entry.build(&books) {
                Ok(voucher) => voucher,
                Err(why) => return Ok(Err(format!("{at}: {why}"))),
            };
            if let Some(id) = repeats.take(&voucher, voucher.number.as_deref())
                && let Some(held) = books.vouchers.get(&id)
            {
                return Ok(Err(format!(
                    "{at}: it looks the same as {} in the books: the same date, type, party and \
                     amounts",
                    named(&books.masters, held)
                )));
            }
            match self.gst_problem(&voucher, &books) {
                Ok(GstLook::Agrees) => {}
                Ok(GstLook::NotWorkedOut(why)) => {
                    notes.push(format!("{at} was saved with no GST worked out: {why}"));
                }
                Ok(GstLook::Refused(why)) => return Ok(Err(format!("{at}: {why}"))),
                Err(e @ ApiError::Gst(_)) => return Ok(Err(format!("{at}: {e}"))),
                Err(e) => return Err(e),
            }
            let command = match self.untaxed_at_source(voucher) {
                Ok(Outcome::Value(voucher)) => Ok(Command::PostVoucher(voucher)),
                Ok(Outcome::Unsupported(u)) => Err(format!("{}: {}", u.what, u.reason)),
                Err(e @ (ApiError::Engine(_) | ApiError::Tds(_))) => Err(e.to_string()),
                Err(e) => return Err(e),
            };
            if let Err(why) = self.add(&mut books, &mut all, command)? {
                return Ok(Err(format!("{at}: {why}")));
            }
        }
        Ok(Ok(all))
    }

    /// Looks at the GST of an invoice before it is planned. The post itself refuses tax lines that
    /// differ from the engine's; it takes an invoice with none, which a screen has shown the tax
    /// of, and here nobody has seen it.
    fn gst_problem(&self, voucher: &Voucher, books: &Books) -> Result<GstLook, ApiError> {
        if voucher.mode != VoucherMode::AccountingInvoice {
            return Ok(GstLook::Agrees);
        }
        let typed = !typed_tax_lines(voucher, books).is_empty();
        Ok(match self.voucher_gst(voucher)? {
            Outcome::Unsupported(u) if typed => GstLook::Refused(format!(
                "its GST lines cannot be checked: {}: {}",
                u.what, u.reason
            )),
            Outcome::Unsupported(u) => GstLook::NotWorkedOut(format!("{}: {}", u.what, u.reason)),
            Outcome::Value(_) if typed => GstLook::Agrees,
            Outcome::Value(gst) => {
                let heads = [
                    ("CGST", gst.totals.cgst),
                    ("SGST", gst.totals.sgst),
                    ("UTGST", gst.totals.utgst),
                    ("IGST", gst.totals.igst),
                    ("cess", gst.totals.cess),
                ];
                let due: Vec<String> = heads
                    .into_iter()
                    .filter(|(_, tax)| *tax != Paise::ZERO)
                    .map(|(head, tax)| format!("{head} {:.2}", tax.to_rupees()))
                    .collect();
                if due.is_empty() {
                    GstLook::Agrees
                } else {
                    GstLook::Refused(format!(
                        "it has no GST lines, and the GST engine works out {}",
                        due.join(", ")
                    ))
                }
            }
        })
    }

    /// Plans `command` on `books` and brings them, and the ones held for the moment, up to date.
    /// The inner error is a refusal.
    fn add(
        &mut self,
        books: &mut Books,
        all: &mut Vec<Event>,
        command: Result<Command, String>,
    ) -> Result<Result<(), String>, ApiError> {
        let command = match command {
            Ok(command) => command,
            Err(why) => return Ok(Err(why)),
        };
        let numbers = NumberIndex::build(books);
        let events = match self.plan_in(books, &numbers, command) {
            Ok(Outcome::Value(events)) => events,
            Ok(Outcome::Unsupported(u)) => return Ok(Err(format!("{}: {}", u.what, u.reason))),
            Err(
                e @ (ApiError::Engine(_)
                | ApiError::DeletedLedger { .. }
                | ApiError::Gst(_)
                | ApiError::Tds(_)),
            ) => return Ok(Err(e.to_string())),
            Err(e) => return Err(e),
        };
        match follow(books, &events)? {
            Followed::Current => {}
            Followed::Reload => {
                return Ok(Err(
                    "the books must be read again before the next entry can be checked".to_owned(),
                ));
            }
        }
        self.cache = Cache::Ready(Box::new(books.clone()));
        all.extend(events);
        Ok(Ok(()))
    }
}

/// What [`Api::gst_problem`] found.
enum GstLook {
    /// Nothing against it so far.
    Agrees,
    /// It has no GST lines, and the engine cannot say whether it should.
    NotWorkedOut(String),
    /// It is not to be posted.
    Refused(String),
}

/// The text of a field with nothing around it, or `None` when it is blank or missing.
fn given(text: Option<&String>) -> Option<&str> {
    text.map(|t| t.trim()).filter(|t| !t.is_empty())
}

fn amount(text: &str) -> Result<Paise, String> {
    parse_amount(text).map_err(|_| {
        format!(
            "'{text}' is not an amount in rupees: digits, with at most two decimals and no sign; \
             nothing is rounded"
        )
    })
}

/// The amount of a line or a bill, which the voucher screen does not take as zero either.
fn posted_amount(text: &str) -> Result<Paise, String> {
    let read = amount(text)?;
    if read == Paise::ZERO {
        return Err("a line or bill of zero is not posted".to_owned());
    }
    Ok(read)
}

fn date(text: &str) -> Result<Date, String> {
    let format = time::macros::format_description!("[year]-[month]-[day]");
    Date::parse(text, &format).map_err(|_| format!("'{text}' is not a date as YYYY-MM-DD"))
}

fn state(code: u8) -> Result<StateCode, String> {
    StateCode::new(code).map_err(|e| e.to_string())
}

fn group_named<'a>(books: &'a Books, name: &str) -> Result<&'a Group, String> {
    let mut found = books.masters.groups.values().filter(|g| g.name == name);
    found
        .next()
        .ok_or_else(|| format!("there is no group '{name}'"))
}

fn ledger_named<'a>(books: &'a Books, name: &str) -> Result<&'a Ledger, String> {
    let mut found = books.masters.ledgers.values().filter(|l| l.name == name);
    found
        .next()
        .ok_or_else(|| format!("there is no ledger '{name}'"))
}

impl GroupEntry {
    fn command(&self, books: &Books) -> Result<Command, String> {
        let parent = group_named(books, &self.under)?;
        Ok(Command::CreateGroup(Group {
            id: ledgerly_core::GroupId(0),
            name: self.name.trim().to_owned(),
            aliases: Vec::new(),
            parent: Some(parent.id),
            reserved: None,
            nature: None,
            affects_gross_profit: false,
            ineligible_itc: None,
            tally: None,
        }))
    }
}

impl LedgerEntry {
    fn build(&self, books: &Books) -> Result<Ledger, String> {
        let group = group_named(books, &self.under)?;
        let opening = match given(self.opening.as_ref()) {
            None => Paise::ZERO,
            Some(text) => amount(text)?,
        };
        let opening = match self.opening_side {
            Some(side) if opening != Paise::ZERO => side.of(opening),
            None if opening != Paise::ZERO => {
                return Err("the opening balance needs its opening_side, Dr or Cr".to_owned());
            }
            Some(_) | None => SignedAmount::dr(Paise::ZERO),
        };
        if self.bill_wise && !books.company.features.bill_wise {
            return Err("this company does not keep bill-wise details".to_owned());
        }
        if self.credit_days.is_some() && !self.bill_wise {
            return Err("credit_days apply only to a bill_wise ledger".to_owned());
        }
        Ok(Ledger {
            ineligible_itc: None,
            id: LedgerId(0),
            name: self.name.trim().to_owned(),
            aliases: Vec::new(),
            group: Some(group.id),
            opening,
            bill_wise: self.bill_wise.then_some(BillWiseConfig {
                default_credit_days: self.credit_days,
            }),
            cost_centres_applicable: false,
            party: self.party.as_ref().map(PartyEntry::build).transpose()?,
            bank: self.bank.as_ref().map(BankEntry::build).transpose()?,
            tax: self.tax.as_ref().map(TaxEntry::build).transpose()?,
            gst: self.gst.as_ref().map(GstEntry::build).transpose()?,
            reserved: None,
            tally: None,
            closing_values: Vec::new(),
        })
    }
}

impl PartyEntry {
    /// The rules of the ledger screen: a registered party has a GSTIN, any other has none, and the
    /// state and PAN agree with it.
    fn build(&self) -> Result<PartyDetails, String> {
        let gstin = given(self.gstin.as_ref())
            .map(|text| Gstin::parse(text).map_err(|e| format!("the party's GSTIN: {e}")))
            .transpose()?;
        let (registration, registered) = match self.registration {
            Registration::Regular => (RegistrationType::Regular, true),
            Registration::Composition => (RegistrationType::Composition, true),
            Registration::Unregistered => (RegistrationType::Unregistered, false),
            Registration::Consumer => (RegistrationType::Consumer, false),
        };
        if registered != gstin.is_some() {
            return Err(if registered {
                "a registered party needs its GSTIN".to_owned()
            } else {
                "this registration has no GSTIN".to_owned()
            });
        }
        let named = gstin.as_ref().and_then(Gstin::state);
        let given_state = self.state.map(state).transpose()?;
        if let (Some(named), Some(given)) = (named, given_state)
            && named != given
        {
            return Err("the state is not the one the GSTIN begins with".to_owned());
        }
        let state = given_state.or(named);
        let pan = given(self.pan.as_ref())
            .map(|text| Pan::parse(text).map_err(|e| format!("the party's PAN: {e}")))
            .transpose()?;
        if let (Some(gstin), Some(pan)) = (&gstin, &pan)
            && gstin.pan_str() != pan.as_str()
        {
            return Err("the PAN is not the one inside the GSTIN".to_owned());
        }
        let pincode = given(self.pincode.as_ref());
        if pincode.is_some_and(|p| p.len() != 6 || !p.bytes().all(|b| b.is_ascii_digit())) {
            return Err("an Indian PIN code has six digits".to_owned());
        }
        Ok(PartyDetails {
            registration,
            gstin,
            uin: None,
            pan,
            state,
            address: Address {
                lines: self.address.clone(),
                pincode: pincode.map(str::to_owned),
                state,
                country: "India".to_owned(),
            },
            price_level: None,
            ecommerce_operator: None,
            registration_changes: Vec::new(),
        })
    }
}

impl BankEntry {
    fn build(&self) -> Result<BankDetails, String> {
        let (number, name, ifsc) = (
            self.account_number.trim(),
            self.bank_name.trim(),
            self.ifsc.trim(),
        );
        if number.is_empty() || name.is_empty() {
            return Err("a bank account needs its account_number and bank_name".to_owned());
        }
        // As the ledger screen asks: four capital letters, a zero, six letters or digits.
        let shaped = ifsc.len() == 11
            && ifsc.bytes().enumerate().all(|(at, b)| match at {
                0..=3 => b.is_ascii_uppercase(),
                4 => b == b'0',
                _ => b.is_ascii_uppercase() || b.is_ascii_digit(),
            });
        if !shaped {
            return Err(format!(
                "'{ifsc}' is not an IFSC: four capital letters, a zero, then six letters or digits"
            ));
        }
        Ok(BankDetails {
            account_number: number.to_owned(),
            ifsc: ifsc.to_owned(),
            bank_name: name.to_owned(),
            branch: self.branch.trim().to_owned(),
        })
    }
}

impl TaxEntry {
    fn build(&self) -> Result<TaxDetails, String> {
        Ok(TaxDetails {
            kind: match self.kind {
                TaxKind::Cgst => TaxLedgerKind::Cgst,
                TaxKind::Sgst => TaxLedgerKind::Sgst,
                TaxKind::Utgst => TaxLedgerKind::Utgst,
                TaxKind::Igst => TaxLedgerKind::Igst,
                TaxKind::Cess => TaxLedgerKind::Cess,
                TaxKind::Tds => TaxLedgerKind::Tds,
                TaxKind::Tcs => TaxLedgerKind::Tcs,
                TaxKind::Other => TaxLedgerKind::Other,
            },
            rate_percent: given(self.rate.as_ref()).map(parse_percent).transpose()?,
        })
    }
}

impl GstEntry {
    fn build(&self) -> Result<GstClassification, String> {
        let taxability = parse_taxability(&self.taxability)?;
        Ok(GstClassification {
            hsn: given(self.hsn.as_ref())
                .map(|text| Hsn::parse(text).map_err(|e| format!("HSN or SAC '{text}': {e}")))
                .transpose()?,
            taxability,
            rate_percent: taxable_rate(taxability, given(self.rate.as_ref()).unwrap_or_default())?,
            nature: given(self.nature.as_ref()).map(parse_nature).transpose()?,
            reverse_charge: self.reverse_charge,
        })
    }
}

impl VoucherEntry {
    fn build(&self, books: &Books) -> Result<Voucher, String> {
        let kind = self.kind.trim();
        let types = &books.masters.voucher_types;
        let voucher_type = types
            .values()
            .find(|t| t.name == kind && t.active)
            .ok_or_else(|| format!("there is no active voucher type '{kind}'"))?;
        let invoice = only_ledger_lines(voucher_type.base)?;
        let gstin = given(self.gstin.as_ref())
            .map(|text| Gstin::parse(text).map_err(|e| format!("the company's GSTIN: {e}")))
            .transpose()?;
        if let Some(gstin) = &gstin
            && !books
                .company
                .registrations
                .iter()
                .any(|r| r.gstin == *gstin)
        {
            return Err(format!("{gstin} is not a GSTIN of this company"));
        }
        let text = |t: Option<&String>| given(t).map(Box::<str>::from);
        let voucher = Voucher {
            id: VoucherId(0),
            type_id: voucher_type.id,
            number: text(self.number.as_ref()),
            date: date(&self.date)?,
            status: if self.optional {
                VoucherStatus::Optional
            } else {
                VoucherStatus::Regular
            },
            // The GST of an invoice is worked out and compared; that of a plain voucher is not.
            mode: if invoice && books.company.features.gst {
                VoucherMode::AccountingInvoice
            } else {
                VoucherMode::AsVoucher
            },
            party: given(self.party.as_ref())
                .map(|name| ledger_named(books, name).map(|l| l.id))
                .transpose()?,
            place_of_supply: self.place_of_supply.map(state).transpose()?,
            reverse_charge: false,
            reference: text(self.reference.as_ref()),
            reference_date: given(self.reference_date.as_ref()).map(date).transpose()?,
            narration: self.narration.trim().into(),
            ledger_lines: self
                .lines
                .iter()
                .map(|line| line.build(books))
                .collect::<Result<Vec<_>, _>>()?
                .into(),
            inventory_lines: Vec::new().into(),
            gst: None,
            tally: None,
            rare: RareFields {
                gst_registration: gstin,
                ..RareFields::EMPTY
            }
            .into(),
        };
        if let Some(why) = reverse_charge_refusal(&voucher, books) {
            return Err(why);
        }
        if books.company.features.gst
            && books.company.registrations.len() > 1
            && voucher.rare.gst_registration.is_none()
            && ledgerly_gst::registration::needs_registration(&voucher, &books.masters)
                .map_err(|e| e.to_string())?
        {
            return Err(
                "the company has several GSTINs: give the one it is of as \"gstin\"".to_owned(),
            );
        }
        Ok(voucher)
    }
}

/// Whether a kind of voucher made of ledger lines is an invoice or note; refuses one that needs more.
fn only_ledger_lines(base: BaseVoucherKind) -> Result<bool, String> {
    match base {
        BaseVoucherKind::Contra
        | BaseVoucherKind::Payment
        | BaseVoucherKind::Receipt
        | BaseVoucherKind::Journal => Ok(false),
        BaseVoucherKind::Sales
        | BaseVoucherKind::Purchase
        | BaseVoucherKind::CreditNote
        | BaseVoucherKind::DebitNote => Ok(true),
        BaseVoucherKind::Memorandum
        | BaseVoucherKind::ReversingJournal
        | BaseVoucherKind::ReceiptNote
        | BaseVoucherKind::DeliveryNote
        | BaseVoucherKind::RejectionIn
        | BaseVoucherKind::RejectionOut
        | BaseVoucherKind::StockJournal
        | BaseVoucherKind::PhysicalStock
        | BaseVoucherKind::SalesOrder
        | BaseVoucherKind::PurchaseOrder => Err(format!(
            "a voucher of kind {base:?} is not posted from this form; enter it on its screen"
        )),
    }
}

impl LineEntry {
    fn build(&self, books: &Books) -> Result<LedgerLine, String> {
        let ledger = ledger_named(books, &self.ledger)?;
        let name = &ledger.name;
        match (ledger.bill_wise.is_some(), self.bills.is_empty()) {
            (true, true) => {
                return Err(format!(
                    "'{name}' keeps balances bill by bill: give the line's bills (On Account when \
                     it is for none)"
                ));
            }
            (false, false) => {
                return Err(format!("'{name}' does not keep balances bill by bill"));
            }
            (true, false) | (false, true) => {}
        }
        if ledger.cost_centres_applicable {
            return Err(format!(
                "'{name}' is allocated to cost centres, which this form does not have; enter the \
                 voucher on its screen"
            ));
        }
        let bank = match (&ledger.bank, &self.bank) {
            (Some(_), Some(bank)) => Some(bank.build()?),
            (None, None) => None,
            (Some(_), None) => {
                return Err(format!(
                    "'{name}' is a bank account: give the line's bank, with its type"
                ));
            }
            (None, Some(_)) => return Err(format!("'{name}' is not a bank account")),
        };
        Ok(LedgerLine {
            rare: LineRareFields {
                bank,
                ..LineRareFields::EMPTY
            }
            .into(),
            ledger: ledger.id,
            amount: self.side.of(posted_amount(&self.amount)?),
            bills: self
                .bills
                .iter()
                .map(|bill| bill.build(self.side, ledger.bill_wise.as_ref()))
                .collect::<Result<Vec<_>, _>>()?
                .into(),
            cost: Vec::new().into(),
        })
    }
}

impl BillEntry {
    /// A New Ref with neither a due date nor credit days takes the ledger's, as an invoice's does.
    fn build(&self, side: Side, ledger: Option<&BillWiseConfig>) -> Result<BillAllocation, String> {
        let kind = parse_bill_type(&self.kind)?;
        let name = self.name.trim();
        if name.is_empty() != (kind == BillRefKind::OnAccount) {
            return Err(
                "a bill needs its name, and On Account, which is for no bill, has none".to_owned(),
            );
        }
        if self.due_date.is_some() && self.credit_days.is_some() {
            return Err("give a bill's due_date or its credit_days, not both".to_owned());
        }
        let usual = ledger
            .and_then(|l| l.default_credit_days)
            .filter(|_| kind == BillRefKind::New && self.due_date.is_none());
        Ok(BillAllocation {
            kind,
            name: name.to_owned(),
            due_date: self.due_date.as_deref().map(date).transpose()?,
            credit_days: self.credit_days.or(usual),
            amount: side.of(posted_amount(&self.amount)?),
        })
    }
}

impl BankLineEntry {
    fn build(&self) -> Result<BankAllocation, String> {
        let kind = self.kind.trim();
        let instrument: InstrumentKind = TRANSACTION_TYPES
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(kind))
            .map(|(_, instrument)| *instrument)
            .ok_or_else(|| {
                format!("'{kind}' is not one of Cheque, NEFT, RTGS, IMPS, UPI, Card or Other")
            })?;
        Ok(BankAllocation {
            instrument,
            instrument_number: given(self.number.as_ref()).map(str::to_owned),
            instrument_date: given(self.date.as_ref()).map(date).transpose()?,
            // Set only by a match with the bank's statement that a person confirms.
            bank_date: None,
            favouring: given(self.favouring.as_ref()).map(str::to_owned),
        })
    }
}
