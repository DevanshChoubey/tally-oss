//! The currencies screen (S26): the company's foreign currencies, their rates of exchange and the
//! ledgers kept in a currency.
//!
//! # What it shows
//!
//! Each currency with its symbol, formal name, ISO code and number of decimal places, and its
//! latest Standard Rate with the date it applies from (blank when no Standard Rate is entered).
//! Beside them, each ledger kept in a currency. The mock states are `currencies.default`,
//! `.new`, `.rates` and `.ledger` (design/mock-v2/index.html, `SCREENS.currencies`).
//!
//! # What it does
//!
//! Alt+C opens the new currency form: Symbol, Formal name, ISO currency code, Number of decimal
//! places, Show amounts in millions, Suffix symbol to amount, Add space between amount and symbol,
//! Word representing amount after decimal and No. of decimal places for amounts in words, in that
//! order (`help.tallysolutions.com/create-alter-or-delete-currencies/`, read 2026-11-30). The page
//! gives no defaults, so every field starts empty and every field must be given.
//!
//! Ctrl+Enter opens the rates of exchange for a date: Std Rate, Selling Rate and Buying Rate
//! (`help.tallysolutions.com/set-up-forex-rates/`, read 2026-11-30); an empty rate is not entered.
//!
//! Alt+L keeps a ledger in a currency (the currency FAQ,
//! `help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/`, read 2026-11-30,
//! names a Currency field on the ledger). An opening balance is typed in the currency with its
//! rate, `$100 @ 80`; the rupee opening is the amount times the rate
//! ([`ledgerly_model::base_value`]). An empty Currency keeps the ledger in rupees again. The
//! engine refuses a change on a ledger that vouchers post to.
//!
//! Alt+B breaks a bill-wise party's opening balance into bills, each in a foreign currency at its
//! own rate (the currency FAQ, Q2; see [`bills`]).
//!
//! Alt+V makes a voucher class of the Journal voucher type for forex gain/loss adjustments (the
//! help's "Account for Forex Gain or Loss"; see [`class`]).
//!
//! Ctrl+A saves through the engine as an audited master change; a refusal keeps the form open
//! with the engine's reason. Esc closes a form. The screen is read again after each change.

#![allow(clippy::float_arithmetic, reason = "layout in points")]

use egui::{Key, Modifiers, RichText, Ui};
use ledgerly_api::{Api, Command, CurrencyCommand, DatedRates};
use ledgerly_core::{CurrencyId, Decimal, FinancialYear, Outcome, Rate, SignedAmount};
use ledgerly_model::{Currency, ForexAmount, LedgerCurrency};
use time::Date;

use crate::i18n::{t, tf};
use crate::screen::{AppCtx, KeyHint, Screen, ScreenAction};
use crate::screens::home::draw::{split_from, title};
use crate::screens::voucher_entry::{parse_entry_date, parse_forex};
use crate::screens::voucher_sheet::FIELD_HEIGHT;
use crate::screens::wire::{Done, Latest};
use crate::theme::{TEXT_BODY, TEXT_INPUT, TEXT_META};
use crate::ui::button::{BUTTON_HEIGHT, ButtonKind, button, button_width};
use crate::ui::card::{card, card_flush};
use crate::ui::format::date as day;
use crate::ui::icon::Icon;
use crate::ui::keycap::keycap;
use crate::ui::mock_table::{self, Width};
use crate::ui::note::{NoteKind, note_with_icon};
use crate::ui::page_head::page_head_with;
use crate::ui::{a11y, para_text, tokens};
use crate::worker::ApiWorker;

pub mod bills;
pub mod class;
pub use bills::BillsForm;
pub use class::ClassForm;

/// The room kept between the subtitle and the head buttons.
const HEAD_GAP: f32 = 24.0;

/// A button of the page head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeadButton {
    New,
    Rates,
    Ledger,
    Adjust,
    Bills,
}

impl HeadButton {
    fn label(self) -> &'static str {
        match self {
            Self::New => "currencies.btn.new",
            Self::Rates => "currencies.btn.rates",
            Self::Ledger => "currencies.btn.ledger",
            Self::Adjust => "currencies.btn.adjust",
            Self::Bills => "currencies.btn.bills",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::New => "Alt+C",
            Self::Rates => "Ctrl+Enter",
            Self::Ledger => "Alt+L",
            Self::Adjust => "Alt+J",
            Self::Bills => "Alt+B",
        }
    }
}

const CURRENCY_COLUMNS: [Width; 6] = [
    Width::Fixed(64.0),
    Width::Rest,
    Width::Fixed(80.0),
    Width::Fixed(80.0),
    Width::Fixed(80.0),
    Width::Fixed(110.0),
];

/// Which columns of the currencies table are figures, set at the right.
const CURRENCY_FIGURES: [bool; 6] = [false, false, false, true, true, false];

/// One currency as the table lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrencyRow {
    /// The currency.
    pub id: CurrencyId,
    /// Its symbol.
    pub symbol: String,
    /// Its formal name.
    pub formal_name: String,
    /// Its ISO currency code.
    pub iso_code: String,
    /// Its number of decimal places.
    pub decimal_places: u8,
    /// The latest Standard Rate entered and the date it applies from; `None` when none is.
    pub standard: Option<(Rate, Date)>,
    /// Its fields as the alteration form shows them.
    pub fields: NewForm,
}

/// One ledger kept in a currency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptRow {
    /// The ledger's name.
    pub ledger: String,
    /// The formal name of the currency it is kept in.
    pub currency: String,
}

/// What one read of the screen brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    /// The currencies, in the order they were created.
    pub currencies: Vec<CurrencyRow>,
    /// The ledgers kept in a currency, in ledger order.
    pub kept: Vec<KeptRow>,
    /// The company's first financial year, for dates typed without a year.
    pub fy: FinancialYear,
    /// The ledgers with opening bills, by name, each with its bills as the form's lines.
    pub opening_bills: Vec<(String, String)>,
}

/// Where the screen stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurrenciesState {
    /// The currencies are being read.
    Loading,
    /// The currencies were read.
    Ready(Read),
    /// They could not be read.
    Failed(String),
}

/// The new currency form's typed text, in the order the fields are given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewForm {
    /// Symbol.
    pub symbol: String,
    /// Formal name.
    pub formal_name: String,
    /// ISO currency code.
    pub iso_code: String,
    /// Number of decimal places.
    pub decimal_places: String,
    /// Show amounts in millions: Yes or No.
    pub millions: String,
    /// Suffix symbol to amount: Yes or No.
    pub suffix: String,
    /// Add space between amount and symbol: Yes or No.
    pub space: String,
    /// Word representing amount after decimal.
    pub word: String,
    /// No. of decimal places for amounts in words.
    pub words_decimal_places: String,
}

/// The rates of exchange form's typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RatesForm {
    /// The currency, by symbol.
    pub currency: String,
    /// The date the rates apply from.
    pub date: String,
    /// Std Rate.
    pub standard: String,
    /// Selling Rate.
    pub selling: String,
    /// Buying Rate.
    pub buying: String,
    /// The TT buying rate TDS is worked at (round s50; Income-tax Rules, rule 207).
    pub tt_buying: String,
}

/// The ledger currency form's typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LedgerForm {
    /// The ledger, by name.
    pub ledger: String,
    /// The currency, by symbol; empty keeps the ledger in rupees.
    pub currency: String,
    /// The opening balance in the currency with its rate, `$100 @ 80`; empty for none.
    pub opening: String,
    /// The side of the opening balance: Dr or Cr.
    pub side: String,
}

/// The form that is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
    /// A new currency.
    New(Box<NewForm>),
    /// Rates of exchange for a date.
    Rates(RatesForm),
    /// Keep a ledger in a currency.
    Ledger(LedgerForm),
    /// Alter a currency (Enter on the cursor's currency); Alt+D deletes it.
    Alter(Box<AlterForm>),
    /// The forex gain or loss adjustment journal (Alt+J).
    Adjust(AdjustForm),
    /// The opening bills of a bill-wise party ledger (Alt+B).
    Bills(BillsForm),
    /// A voucher class of the Journal voucher type (Alt+V).
    Class(ClassForm),
}

/// The forex gain or loss adjustment form's typed text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdjustForm {
    /// The date the gain or loss is adjusted on.
    pub date: String,
    /// The forex gain/loss ledger, by name.
    pub ledger: String,
}

/// The alteration form of one currency: its fields as typed text, filled in from the master.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlterForm {
    /// The currency being altered.
    pub id: CurrencyId,
    /// Its fields.
    pub fields: NewForm,
}

/// What a change brought back: `Err` holds the reason it was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Changed {
    /// A currency was created.
    Created {
        name: String,
        result: Result<(), String>,
    },
    /// The adjustment journal was posted (its number) or refused.
    Adjusted {
        date: Date,
        result: Result<String, String>,
    },
    /// A currency was altered.
    Altered {
        name: String,
        result: Result<(), String>,
    },
    /// A currency was deleted.
    Deleted {
        name: String,
        result: Result<(), String>,
    },
    /// Rates were entered for a date.
    Rates {
        symbol: String,
        date: Date,
        /// Every rate was blank, so the date's entry was removed (currency FAQ (e)).
        removed: bool,
        result: Result<(), String>,
    },
    /// A ledger's opening bills were saved: how many, and the opening balance they make.
    Bills {
        ledger: String,
        count: usize,
        result: Result<SignedAmount, String>,
    },
    /// A voucher class was saved on the Journal voucher type (its name).
    Class {
        name: String,
        result: Result<String, String>,
    },
    /// A ledger's currency was set.
    Ledger {
        ledger: String,
        currency: Option<String>,
        /// The opening the ledger now has, with the foreign amount it was typed as.
        result: Result<Option<(SignedAmount, String)>, String>,
    },
}

/// The currencies screen.
#[derive(Debug)]
pub struct CurrenciesScreen {
    /// Esc on typed text asks first.
    typed: crate::ui::leave::Typed,
    state: CurrenciesState,
    load: Latest<Result<Read, String>>,
    started: bool,
    selected: usize,
    form: Option<Form>,
    focus_first: bool,
    form_error: Option<String>,
    job: Latest<Changed>,
    note: Option<(NoteKind, String)>,
}

impl Default for CurrenciesScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl CurrenciesScreen {
    /// The screen, before it has read the currencies.
    #[must_use]
    pub fn new() -> Self {
        Self {
            typed: crate::ui::leave::Typed::default(),
            state: CurrenciesState::Loading,
            load: Latest::default(),
            started: false,
            selected: 0,
            form: None,
            focus_first: false,
            form_error: None,
            job: Latest::default(),
            note: None,
        }
    }

    /// Where the screen stands.
    #[must_use]
    pub fn state(&self) -> &CurrenciesState {
        &self.state
    }

    /// The currencies, when they were read.
    #[must_use]
    pub fn currencies(&self) -> &[CurrencyRow] {
        match &self.state {
            CurrenciesState::Ready(read) => &read.currencies,
            CurrenciesState::Loading | CurrenciesState::Failed(_) => &[],
        }
    }

    /// The ledgers kept in a currency, when they were read.
    #[must_use]
    pub fn kept(&self) -> &[KeptRow] {
        match &self.state {
            CurrenciesState::Ready(read) => &read.kept,
            CurrenciesState::Loading | CurrenciesState::Failed(_) => &[],
        }
    }

    /// The open form, if any.
    #[must_use]
    pub fn form(&self) -> Option<&Form> {
        self.form.as_ref()
    }

    /// The open form, for typing into it.
    pub fn form_mut(&mut self) -> Option<&mut Form> {
        self.form.as_mut()
    }

    /// Why the form was not saved, when it was not.
    #[must_use]
    pub fn form_error(&self) -> Option<&str> {
        self.form_error.as_deref()
    }

    /// The note the screen shows, when there is one.
    #[must_use]
    pub fn note(&self) -> Option<&str> {
        self.note.as_ref().map(|(_, text)| text.as_str())
    }

    /// Whether a call is running.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.load.is_pending() || self.job.is_pending()
    }

    fn start_load(&mut self, worker: &ApiWorker) {
        self.load.start(worker, read_all);
    }

    fn tick(&mut self, worker: &ApiWorker) {
        if !self.started || (self.load.is_stale() && !self.job.is_pending()) {
            self.started = true;
            self.start_load(worker);
        }
        if let Some(done) = self.load.poll() {
            self.state = match done {
                Done::Ready(Ok(read)) => CurrenciesState::Ready(read),
                Done::Ready(Err(why)) => CurrenciesState::Failed(why),
                Done::Lost => CurrenciesState::Failed(t("currencies.worker_stopped")),
            };
            let count = self.currencies().len();
            self.selected = self.selected.min(count.saturating_sub(1));
        }
        if let Some(done) = self.job.poll() {
            self.finish(done);
            self.start_load(worker);
        }
    }

    /// The symbol of the currency on the cursor; empty with none.
    fn cursor_symbol(&self) -> String {
        self.currencies()
            .get(self.selected)
            .map_or_else(String::new, |c| c.symbol.clone())
    }

    /// The screen with the opening bills form open, as Alt+B opens it.
    #[must_use]
    pub fn at_opening_bills() -> Self {
        let mut screen = Self::new();
        screen.open(Form::Bills(BillsForm::default()));
        screen
    }

    fn open(&mut self, form: Form) {
        self.form = Some(form);
        self.form_error = None;
        self.focus_first = true;
    }

    fn open_new(&mut self) {
        self.open(Form::New(Box::default()));
    }

    fn open_alter(&mut self) {
        let Some(row) = self.currencies().get(self.selected) else {
            return;
        };
        let form = AlterForm {
            id: row.id,
            fields: row.fields.clone(),
        };
        self.open(Form::Alter(Box::new(form)));
    }

    fn open_rates(&mut self) {
        let currency = self.cursor_symbol();
        self.open(Form::Rates(RatesForm {
            currency,
            ..RatesForm::default()
        }));
    }

    fn open_ledger(&mut self) {
        let currency = self.cursor_symbol();
        self.open(Form::Ledger(LedgerForm {
            currency,
            side: "Dr".to_owned(),
            ..LedgerForm::default()
        }));
    }

    fn fy(&self) -> Option<FinancialYear> {
        match &self.state {
            CurrenciesState::Ready(read) => Some(read.fy),
            CurrenciesState::Loading | CurrenciesState::Failed(_) => None,
        }
    }

    fn save(&mut self, worker: &ApiWorker) {
        let Some(form) = self.form.clone() else {
            return;
        };
        let started = match form {
            Form::New(f) => self.save_new(worker, &f),
            Form::Rates(f) => self.save_rates(worker, &f),
            Form::Ledger(f) => self.save_ledger(worker, &f),
            Form::Alter(f) => self.save_alter(worker, &f),
            Form::Adjust(f) => self.save_adjust(worker, &f),
            Form::Bills(f) => self.save_bills(worker, &f),
            Form::Class(f) => self.save_class(worker, &f),
        };
        match started {
            Ok(()) => self.form_error = None,
            Err(why) => self.form_error = Some(tf("currencies.not_saved", &[("why", &why)])),
        }
    }

    fn save_new(&mut self, worker: &ApiWorker, f: &NewForm) -> Result<(), String> {
        let currency = new_currency(f)?;
        let name = currency.formal_name.clone();
        self.job.start(worker, move |api: &mut Api| {
            let result = refusal(api.execute(Command::Currency(CurrencyCommand::Create(currency))));
            Changed::Created { name, result }
        });
        Ok(())
    }

    fn save_adjust(&mut self, worker: &ApiWorker, f: &AdjustForm) -> Result<(), String> {
        let fy = self.fy().ok_or_else(|| t("currencies.loading"))?;
        let date = parse_entry_date(&f.date, fy).map_err(|e| e.to_string())?;
        let name = f.ledger.trim().to_owned();
        if name.is_empty() {
            return Err(tf(
                "currencies.err.empty",
                &[("field", &t("currencies.adjust.ledger"))],
            ));
        }
        self.job.start_asking(worker, move |api: &mut Api| {
            let result = post_adjustment(api, date, &name);
            Changed::Adjusted { date, result }
        });
        Ok(())
    }

    fn save_alter(&mut self, worker: &ApiWorker, f: &AlterForm) -> Result<(), String> {
        let typed = new_currency(&f.fields)?;
        let id = f.id;
        let name = typed.formal_name.clone();
        self.job.start(worker, move |api: &mut Api| {
            let result = master(api, id).and_then(|before| {
                // The form holds the fields; the rates of exchange stay as they are.
                let after = Currency {
                    id,
                    rates: before.rates,
                    tally: before.tally,
                    ..typed
                };
                refusal(api.execute(Command::Currency(CurrencyCommand::Alter(after))))
            });
            Changed::Altered { name, result }
        });
        Ok(())
    }

    /// Alt+D on the alteration form: the engine deletes the currency or says why not.
    fn delete(&mut self, worker: &ApiWorker) {
        let Some(Form::Alter(f)) = &self.form else {
            return;
        };
        let id = f.id;
        let name = self
            .currencies()
            .iter()
            .find(|c| c.id == id)
            .map_or_else(|| f.fields.formal_name.clone(), |c| c.formal_name.clone());
        self.form_error = None;
        self.job.start(worker, move |api: &mut Api| {
            let result = refusal(api.execute(Command::Currency(CurrencyCommand::Delete(id))));
            Changed::Deleted { name, result }
        });
    }

    fn save_rates(&mut self, worker: &ApiWorker, f: &RatesForm) -> Result<(), String> {
        let fy = self.fy().ok_or_else(|| t("currencies.loading"))?;
        let date = parse_entry_date(&f.date, fy).map_err(|e| e.to_string())?;
        let standard = rate(&f.standard, "currencies.new.std")?;
        let selling = rate(&f.selling, "currencies.new.selling")?;
        let buying = rate(&f.buying, "currencies.new.buying")?;
        let tt_buying = rate(&f.tt_buying, "currencies.new.tt_buying")?;
        let symbol = f.currency.trim().to_owned();
        let removed =
            standard.is_none() && selling.is_none() && buying.is_none() && tt_buying.is_none();
        self.job.start(worker, move |api: &mut Api| {
            let result = currency_by_symbol(api, &symbol).and_then(|c| {
                refusal(api.execute(Command::Currency(CurrencyCommand::SetRates {
                    date,
                    rates: vec![DatedRates {
                        currency: c.id,
                        standard,
                        selling,
                        buying,
                        tt_buying,
                    }],
                })))
            });
            Changed::Rates {
                symbol,
                date,
                removed,
                result,
            }
        });
        Ok(())
    }

    fn save_bills(&mut self, worker: &ApiWorker, f: &BillsForm) -> Result<(), String> {
        let ledger = f.ledger.trim().to_owned();
        let fy = self.fy().ok_or_else(|| t("currencies.loading"))?;
        let typed = bills::parse_bills(&f.bills, fy)?;
        self.job.start(worker, move |api: &mut Api| {
            let result = bills::set_opening_bills(api, &ledger, &typed);
            Changed::Bills {
                ledger,
                count: typed.len(),
                result,
            }
        });
        Ok(())
    }

    fn save_class(&mut self, worker: &ApiWorker, f: &ClassForm) -> Result<(), String> {
        let typed = class::parse_class(f)?;
        self.job.start(worker, move |api: &mut Api| Changed::Class {
            name: typed.name.clone(),
            result: class::save_class(api, &typed),
        });
        Ok(())
    }

    fn save_ledger(&mut self, worker: &ApiWorker, f: &LedgerForm) -> Result<(), String> {
        let ledger = f.ledger.trim().to_owned();
        let symbol = f.currency.trim().to_owned();
        let opening = f.opening.trim().to_owned();
        let side = match f.side.trim().to_ascii_lowercase().as_str() {
            "dr" => ledgerly_core::DrCr::Dr,
            "cr" => ledgerly_core::DrCr::Cr,
            _other => return Err(t("currencies.err.side")),
        };
        let typed = match parse_forex(&opening) {
            None if opening.is_empty() => None,
            None => return Err(t("currencies.err.opening")),
            Some(parsed) => Some(parsed.map_err(|e| e.to_string())?),
        };
        if symbol.is_empty() && typed.is_some() {
            return Err(t("currencies.err.opening_no_currency"));
        }
        self.job.start(worker, move |api: &mut Api| {
            let result = set_ledger_currency(api, &ledger, &symbol, typed.as_ref(), side);
            Changed::Ledger {
                ledger,
                currency: (!symbol.is_empty()).then_some(symbol),
                result,
            }
        });
        Ok(())
    }

    /// A voucher class was saved on the Journal type `result` names, or refused.
    fn finish_class(&mut self, name: &str, result: Result<String, String>) {
        match result {
            Ok(journal) => self.finish_form(Ok(()), || {
                tf(
                    "currencies.saved_class",
                    &[("name", name), ("type", &journal)],
                )
            }),
            Err(why) => self.finish_form(Err(why), String::new),
        }
    }

    fn finish(&mut self, done: Done<Changed>) {
        let changed = match done {
            Done::Ready(changed) => changed,
            Done::Lost => {
                self.note = Some((NoteKind::Bad, t("currencies.worker_stopped")));
                return;
            }
        };
        match changed {
            Changed::Created { name, result } => {
                self.finish_form(result, || tf("currencies.saved_new", &[("name", &name)]));
            }
            Changed::Adjusted { date, result } => match result {
                Ok(number) => self.finish_form(Ok(()), || {
                    tf(
                        "currencies.adjusted",
                        &[("number", &number), ("date", &day(date))],
                    )
                }),
                Err(why) => {
                    self.form_error = Some(tf("currencies.not_posted", &[("why", &why)]));
                }
            },
            Changed::Altered { name, result } => {
                self.finish_form(result, || tf("currencies.saved_new", &[("name", &name)]));
            }
            Changed::Deleted { name, result } => match result {
                Ok(()) => self.finish_form(Ok(()), || tf("currencies.deleted", &[("name", &name)])),
                Err(why) => {
                    self.form_error = Some(tf("currencies.not_deleted", &[("why", &why)]));
                }
            },
            Changed::Rates {
                symbol,
                date,
                removed,
                result,
            } => self.finish_form(result, || {
                let key = if removed {
                    "currencies.removed_rates"
                } else {
                    "currencies.saved_rates"
                };
                tf(key, &[("symbol", &symbol), ("date", &day(date))])
            }),
            Changed::Bills {
                ledger,
                count,
                result,
            } => match result {
                Ok(opening) => {
                    self.finish_form(Ok(()), || bills_note(&ledger, count, opening));
                }
                Err(why) => self.finish_form(Err(why), String::new),
            },
            Changed::Class { name, result } => self.finish_class(&name, result),
            Changed::Ledger {
                ledger,
                currency,
                result,
            } => match result {
                Ok(opening) => self.finish_form(Ok(()), || match (currency, opening) {
                    (Some(symbol), Some((amount, typed))) => tf(
                        "currencies.saved_ledger_opening",
                        &[
                            ("ledger", &ledger),
                            ("symbol", &symbol),
                            ("amount", &crate::ui::format::amount(amount.amount)),
                            ("side", &side_label(amount.side)),
                            ("typed", &typed),
                        ],
                    ),
                    (Some(symbol), None) => tf(
                        "currencies.saved_ledger",
                        &[("ledger", &ledger), ("symbol", &symbol)],
                    ),
                    (None, _) => tf("currencies.saved_ledger_rupees", &[("ledger", &ledger)]),
                }),
                Err(why) => self.finish_form(Err(why), String::new),
            },
        }
    }

    /// Closes the form with `saved`'s note, or keeps it open with the refusal.
    fn finish_form(&mut self, result: Result<(), String>, saved: impl FnOnce() -> String) {
        match result {
            Ok(()) => {
                self.form = None;
                self.note = Some((NoteKind::Ok, saved()));
            }
            Err(why) => {
                self.form_error = Some(tf("currencies.not_saved", &[("why", &why)]));
            }
        }
    }

    fn close_form(&mut self) {
        self.form = None;
        self.form_error = None;
    }

    /// Reads this frame's keys; the screen never leaves on a key of its own.
    fn handle_keys(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        self.typed.guard(ui, self.form.is_some());
        if self.form.is_some() {
            let altering = matches!(self.form, Some(Form::Alter(_)));
            let (save, close, delete) = ui.input_mut(|i| {
                (
                    i.consume_key(Modifiers::COMMAND, Key::A),
                    i.consume_key(Modifiers::NONE, Key::Escape),
                    altering && i.consume_key(Modifiers::ALT, Key::D),
                )
            });
            if close {
                self.close_form();
            } else if delete && let Some(w) = worker {
                self.delete(w);
            } else if save && let Some(w) = worker {
                self.save(w);
            }
            return;
        }
        if ui.ctx().text_edit_focused() {
            return;
        }
        // Alt+J first: the plain J below would take it otherwise.
        let adjust = ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::J));
        let opening_bills = ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::B));
        let voucher_class = ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::V));
        let (new, rates, ledger, down, up, alter) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::ALT, Key::C),
                i.consume_key(Modifiers::COMMAND, Key::Enter),
                i.consume_key(Modifiers::ALT, Key::L),
                i.consume_key(Modifiers::NONE, Key::J)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::K)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        if adjust {
            self.open(Form::Adjust(AdjustForm::default()));
        } else if opening_bills {
            self.open(Form::Bills(BillsForm::default()));
        } else if voucher_class {
            self.open(Form::Class(ClassForm::default()));
        } else if alter {
            self.open_alter();
        } else if new {
            self.open_new();
        } else if rates {
            self.open_rates();
        } else if ledger {
            self.open_ledger();
        }
        let count = self.currencies().len();
        if down && count > 0 {
            self.selected = (self.selected + 1).min(count - 1);
        }
        if up {
            self.selected = self.selected.saturating_sub(1);
        }
    }

    fn draw_head(&mut self, ui: &mut Ui) {
        let mut clicked = None;
        let sub = t("currencies.sub");
        // Five head buttons wrap onto two rows, as the mock's flex head does: New currency, Rates
        // of exchange and Ledger currency, then Forex adjustment and Opening bills, each row from
        // the left. The subtitle wraps beside the wider first row.
        let rows: [&[HeadButton]; 2] = [
            &[HeadButton::New, HeadButton::Rates, HeadButton::Ledger],
            &[HeadButton::Adjust, HeadButton::Bills],
        ];
        let gap = ui.spacing().item_spacing.x;
        let row_width = |ui: &Ui, row: &[HeadButton]| {
            row.iter()
                .enumerate()
                .map(|(at, b)| {
                    let before = if at == 0 { 0.0 } else { gap };
                    before + button_width(ui, &t(b.label()), Some(b.key()))
                })
                .sum::<f32>()
        };
        let width = rows
            .iter()
            .map(|row| row_width(ui, row))
            .fold(0.0_f32, f32::max);
        let height = 2.0 * BUTTON_HEIGHT + ui.spacing().item_spacing.y;
        page_head_with(
            ui,
            &t("currencies.title"),
            |ui| {
                ui.set_max_width((ui.available_width() - width - HEAD_GAP).max(160.0));
                let t = tokens(ui);
                ui.add(egui::Label::new(para_text(&sub, TEXT_BODY, t.text_2)).wrap());
            },
            |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(width, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        for row in rows {
                            ui.horizontal(|ui| {
                                for b in row {
                                    let label = t(b.label());
                                    let key = Some(b.key());
                                    if button(ui, &label, key, ButtonKind::Secondary).clicked() {
                                        clicked = Some(*b);
                                    }
                                }
                            });
                        }
                    },
                );
            },
        );
        match clicked {
            Some(HeadButton::New) => self.open_new(),
            Some(HeadButton::Rates) => self.open_rates(),
            Some(HeadButton::Ledger) => self.open_ledger(),
            Some(HeadButton::Adjust) => self.open(Form::Adjust(AdjustForm::default())),
            Some(HeadButton::Bills) => self.open(Form::Bills(BillsForm::default())),
            None => {}
        }
    }

    fn draw(&mut self, ui: &mut Ui, worker: Option<&ApiWorker>) {
        self.draw_head(ui);
        if let Some((kind, text)) = &self.note {
            icon_note(ui, *kind, text);
            ui.add_space(12.0);
        }
        let state = self.state.clone();
        let selected = self.selected;
        let mut clicked = None;
        let (mut save, mut close, mut delete) = (false, false, false);
        split_from(
            ui,
            mock_table::least_width(&CURRENCY_COLUMNS),
            |ui| clicked = draw_left(ui, &state, selected),
            |ui| {
                card(ui, |ui| {
                    let focus = std::mem::take(&mut self.focus_first);
                    let error = self.form_error.clone();
                    match self.form.as_mut() {
                        Some(form) => {
                            (save, close, delete) = draw_form(ui, form, error.as_deref(), focus);
                        }
                        None => draw_kept(ui, &state),
                    }
                });
            },
        );
        if let Some(index) = clicked {
            self.selected = index;
        }
        if close {
            self.close_form();
        } else if delete && let Some(w) = worker {
            self.delete(w);
        } else if save && let Some(w) = worker {
            self.save(w);
        }
    }
}

/// The API's answer to a change: `Err` with its reason when it was refused or failed.
pub(crate) fn refusal<T>(answer: Result<Outcome<T>, ledgerly_api::ApiError>) -> Result<(), String> {
    match answer {
        Ok(Outcome::Value(_)) => Ok(()),
        Ok(Outcome::Unsupported(u)) => Err(u.reason),
        Err(e) => Err(e.to_string()),
    }
}

/// Reads the currencies and the ledgers kept in one.
fn read_all(api: &mut Api) -> Result<Read, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let currencies = books
        .masters
        .currencies
        .values()
        .map(|c| CurrencyRow {
            id: c.id,
            symbol: c.symbol.clone(),
            formal_name: c.formal_name.clone(),
            iso_code: c.iso_code.clone(),
            decimal_places: c.decimal_places,
            standard: c
                .rates
                .iter()
                .rev()
                .find_map(|r| r.standard.map(|s| (s, r.date))),
            fields: form_of(c),
        })
        .collect();
    let kept = books
        .masters
        .ledger_currencies
        .values()
        .map(|k| KeptRow {
            ledger: books
                .masters
                .ledgers
                .get(&k.ledger)
                .map_or_else(|| format!("ledger {}", k.ledger.0), |l| l.name.clone()),
            currency: books.masters.currencies.get(&k.currency).map_or_else(
                || format!("currency {}", k.currency.0),
                |c| c.formal_name.clone(),
            ),
        })
        .collect();
    let fy = FinancialYear::containing(books.company.fy_start).map_err(|e| e.to_string())?;
    Ok(Read {
        currencies,
        kept,
        fy,
        opening_bills: bills::held_lines(&books),
    })
}

/// A Yes or No field, by its label key.
fn yes_no(text: &str, label: &str) -> Result<bool, String> {
    match text.trim().to_ascii_lowercase().as_str() {
        "yes" | "y" => Ok(true),
        "no" | "n" => Ok(false),
        _other => Err(tf("currencies.err.yes_no", &[("field", &t(label))])),
    }
}

/// A count of decimal places, by its label key.
fn places(text: &str, label: &str) -> Result<u8, String> {
    text.trim()
        .parse::<u8>()
        .map_err(|_| tf("currencies.err.places", &[("field", &t(label))]))
}

/// A rate, by its label key; empty is no rate.
fn rate(text: &str, label: &str) -> Result<Option<Rate>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<Decimal>()
        .map(|r| Some(Rate(r)))
        .map_err(|_| tf("currencies.err.rate", &[("field", &t(label))]))
}

/// The currency the form gives. Every field must be given: the help page names no defaults.
///
/// # Errors
/// The reason when a field is empty or not in its form.
pub fn new_currency(f: &NewForm) -> Result<Currency, String> {
    let texts = [
        (&f.symbol, "currencies.new.symbol"),
        (&f.formal_name, "currencies.new.formal_name"),
        (&f.iso_code, "currencies.new.iso"),
        (&f.decimal_places, "currencies.new.places"),
        (&f.millions, "currencies.new.millions"),
        (&f.suffix, "currencies.new.suffix"),
        (&f.space, "currencies.new.space"),
        (&f.word, "currencies.new.word"),
        (&f.words_decimal_places, "currencies.new.words_places"),
    ];
    if let Some((_, label)) = texts.iter().find(|(text, _)| text.trim().is_empty()) {
        return Err(tf("currencies.err.empty", &[("field", &t(label))]));
    }
    Ok(Currency {
        id: CurrencyId(0),
        symbol: f.symbol.trim().to_owned(),
        formal_name: f.formal_name.trim().to_owned(),
        iso_code: f.iso_code.trim().to_owned(),
        decimal_places: places(&f.decimal_places, "currencies.new.places")?,
        show_in_millions: yes_no(&f.millions, "currencies.new.millions")?,
        suffix_symbol: yes_no(&f.suffix, "currencies.new.suffix")?,
        space_between: yes_no(&f.space, "currencies.new.space")?,
        word_after_decimal: f.word.trim().to_owned(),
        words_decimal_places: places(&f.words_decimal_places, "currencies.new.words_places")?,
        rates: Vec::new(),
        tally: None,
    })
}

/// The forex adjustment journal on `date` against the ledger `name`, or why there is none.
fn draft_adjustment(api: &Api, date: Date, name: &str) -> Result<ledgerly_model::Voucher, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let named: Vec<_> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.name == name)
        .collect();
    let ledger = match named.as_slice() {
        [one] => one.id,
        [] => return Err(tf("currencies.err.no_ledger", &[("name", name)])),
        [_, _, ..] => {
            return Err(tf(
                "currencies.err.many_ledgers",
                &[("count", &named.len().to_string()), ("name", name)],
            ));
        }
    };
    match api
        .forex_adjustment_draft(date, ledger)
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(Some(draft)) => Ok(draft),
        Outcome::Value(None) => Err(tf(
            "currencies.err.nothing_to_adjust",
            &[("date", &day(date))],
        )),
        Outcome::Unsupported(u) => Err(u.reason),
    }
}

/// Drafts the forex adjustment journal on `date` against the ledger `name` on the newest books and
/// posts it; its number, or why nothing was posted.
fn post_adjustment(api: &mut Api, date: Date, name: &str) -> Result<String, String> {
    let draft =
        crate::shell::stand::draft_on_newest(api, None, |api| draft_adjustment(api, date, name))?;
    match api
        .execute(Command::PostVoucher(draft))
        .map_err(|e| e.to_string())?
    {
        Outcome::Value(result) => result
            .posted
            .map(|p| p.number.map_or_else(String::new, String::from))
            .ok_or_else(|| t("currencies.err.not_posted")),
        Outcome::Unsupported(u) => Err(u.reason),
    }
}

/// A currency's fields as the form shows them.
fn form_of(c: &Currency) -> NewForm {
    let yes = |b: bool| if b { "Yes" } else { "No" }.to_owned();
    NewForm {
        symbol: c.symbol.clone(),
        formal_name: c.formal_name.clone(),
        iso_code: c.iso_code.clone(),
        decimal_places: c.decimal_places.to_string(),
        millions: yes(c.show_in_millions),
        suffix: yes(c.suffix_symbol),
        space: yes(c.space_between),
        word: c.word_after_decimal.clone(),
        words_decimal_places: c.words_decimal_places.to_string(),
    }
}

/// The currency master `id`, as the books have it now.
fn master(api: &Api, id: CurrencyId) -> Result<Currency, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    books
        .masters
        .currencies
        .get(&id)
        .cloned()
        .ok_or_else(|| tf("currencies.err.gone", &[("id", &id.0.to_string())]))
}

/// The one currency whose symbol is `symbol`, or why there is none.
pub(crate) fn currency_by_symbol(api: &Api, symbol: &str) -> Result<Currency, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let named: Vec<&Currency> = books
        .masters
        .currencies
        .values()
        .filter(|c| c.symbol == symbol)
        .collect();
    match named.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(tf("currencies.err.no_currency", &[("symbol", symbol)])),
        [_, _, ..] => Err(tf(
            "currencies.err.many_currencies",
            &[("count", &named.len().to_string()), ("symbol", symbol)],
        )),
    }
}

/// Keeps the ledger named `name` in the currency whose symbol is `symbol` (rupees when empty),
/// with the opening balance `typed` on `side`.
fn set_ledger_currency(
    api: &mut Api,
    name: &str,
    symbol: &str,
    typed: Option<&crate::screens::voucher_entry::ForexText>,
    side: ledgerly_core::DrCr,
) -> Result<Option<(SignedAmount, String)>, String> {
    let books = match api.books().map_err(|e| e.to_string())? {
        Outcome::Value(b) => b,
        Outcome::Unsupported(u) => return Err(u.reason),
    };
    let named: Vec<_> = books
        .masters
        .ledgers
        .values()
        .filter(|l| l.name == name)
        .collect();
    let mut ledger = match named.as_slice() {
        [one] => (*one).clone(),
        [] => return Err(tf("currencies.err.no_ledger", &[("name", name)])),
        [_, _, ..] => {
            return Err(tf(
                "currencies.err.many_ledgers",
                &[("count", &named.len().to_string()), ("name", name)],
            ));
        }
    };
    let mut replaced = None;
    let currency = if symbol.is_empty() {
        None
    } else {
        let c = currency_by_symbol(api, symbol)?;
        let opening = match typed {
            None => None,
            Some(text) => {
                if text.symbol != c.symbol {
                    return Err(tf(
                        "currencies.err.opening_symbol",
                        &[("typed", &text.symbol), ("symbol", &c.symbol)],
                    ));
                }
                let rupees = text.rupees().map_err(|e| e.to_string())?;
                ledger.opening = match side {
                    ledgerly_core::DrCr::Dr => SignedAmount::dr(rupees),
                    ledgerly_core::DrCr::Cr => SignedAmount::cr(rupees),
                };
                replaced = Some((
                    ledger.opening,
                    format!("{}{} at {}", c.symbol, text.amount, text.rate.0),
                ));
                Some(ForexAmount {
                    currency: c.id,
                    amount: text.amount,
                    rate: text.rate,
                })
            }
        };
        Some(LedgerCurrency {
            ledger: ledger.id,
            currency: c.id,
            opening,
        })
    };
    refusal(
        api.execute(Command::Currency(CurrencyCommand::SetLedgerCurrency {
            ledger: Box::new(ledger),
            currency,
        })),
    )?;
    Ok(replaced)
}

/// The note after opening bills are saved: how many, and the opening balance they make.
fn bills_note(ledger: &str, count: usize, opening: SignedAmount) -> String {
    if count == 0 {
        tf("currencies.removed_bills", &[("ledger", ledger)])
    } else {
        tf(
            "currencies.saved_bills",
            &[
                ("ledger", ledger),
                ("count", &count.to_string()),
                ("amount", &crate::ui::format::amount(opening.amount)),
                ("side", &side_label(opening.side)),
            ],
        )
    }
}

/// `Dr` or `Cr`, as the opening's side is written in every language (as on the report screens).
fn side_label(side: ledgerly_core::DrCr) -> String {
    match side {
        ledgerly_core::DrCr::Dr => "Dr",
        ledgerly_core::DrCr::Cr => "Cr",
    }
    .to_owned()
}

/// The left of the page: the currencies, or the note saying there are none. Returns the row
/// clicked, when one was.
fn draw_left(ui: &mut Ui, state: &CurrenciesState, selected: usize) -> Option<usize> {
    let read = match state {
        CurrenciesState::Loading => {
            // The list is on its way: lines to come, never a count (s28).
            crate::ui::skeleton::lines(
                ui,
                &crate::ui::skeleton::loading(&t("currencies.title")),
                &[0.8, 0.62, 0.72, 0.5],
            );
            return None;
        }
        CurrenciesState::Failed(why) => {
            icon_note(ui, NoteKind::Bad, &tf("currencies.failed", &[("why", why)]));
            return None;
        }
        CurrenciesState::Ready(read) => read,
    };
    if read.currencies.is_empty() {
        icon_note(ui, NoteKind::Warn, &t("currencies.empty"));
        return None;
    }
    let mut clicked = None;
    card_flush(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let head = [
            t("currencies.col.symbol"),
            t("currencies.col.name"),
            t("currencies.col.iso"),
            t("currencies.col.places"),
            t("currencies.col.std"),
            t("currencies.col.from"),
        ];
        let head: Vec<&str> = head.iter().map(String::as_str).collect();
        let cells = read
            .currencies
            .iter()
            .map(|c| {
                let (std, from) = c.standard.map_or((String::new(), String::new()), |(r, d)| {
                    (r.0.normalize().to_string(), day(d))
                });
                let texts = [
                    c.symbol.clone(),
                    c.formal_name.clone(),
                    c.iso_code.clone(),
                    c.decimal_places.to_string(),
                    std,
                    from,
                ];
                texts
                    .into_iter()
                    .zip(CURRENCY_FIGURES)
                    .map(|(text, is_figure)| {
                        if is_figure {
                            figure(text)
                        } else {
                            mock_table::text_owned(text)
                        }
                    })
                    .collect()
            })
            .collect();
        let (_, lines) =
            mock_table::table_rows(ui, &CURRENCY_COLUMNS, Some(&head), cells, Some(selected));
        for (at, (line, c)) in lines.iter().zip(&read.currencies).enumerate() {
            let response = ui.interact(
                *line,
                ui.make_persistent_id(("currency-row", at)),
                egui::Sense::click(),
            );
            a11y::name(
                ui,
                &response,
                egui::Role::Row,
                &format!("{} {}", c.symbol, c.formal_name),
            );
            if response.clicked() {
                clicked = Some(at);
            }
        }
    });
    clicked
}

/// A cell of body text set at the right, as the mock sets a figure (`td.num`).
fn figure<'a>(value: String) -> mock_table::Cell<'a> {
    Box::new(move |ui: &mut Ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            let tk = tokens(ui);
            ui.label(para_text(&value, TEXT_BODY, tk.text));
        });
    })
}

/// The ledgers kept in a currency, then the screen's keys as keycaps.
fn draw_kept(ui: &mut Ui, state: &CurrenciesState) {
    title(ui, &t("currencies.kept.title"));
    let kept: &[KeptRow] = match state {
        CurrenciesState::Ready(read) => &read.kept,
        CurrenciesState::Loading | CurrenciesState::Failed(_) => &[],
    };
    let head = [t("currencies.col.ledger"), t("currencies.col.currency")];
    let head: Vec<&str> = head.iter().map(String::as_str).collect();
    let rows = kept
        .iter()
        .map(|k| {
            vec![
                mock_table::text_owned(k.ledger.clone()),
                mock_table::text_owned(k.currency.clone()),
            ]
        })
        .collect();
    mock_table::table(ui, &[Width::Rest, Width::Fixed(115.0)], Some(&head), rows);
    ui.add_space(8.0);
    let keys = [
        ("Alt+C", "currencies.key.new"),
        ("Ctrl+Enter", "currencies.key.rates"),
        ("Alt+L", "currencies.key.ledger"),
        ("Enter", "currencies.key.alter"),
        ("Alt+J", "currencies.key.adjust"),
        ("Alt+B", "currencies.key.bills"),
        ("Alt+V", "currencies.key.class"),
    ];
    let rows = keys
        .iter()
        .map(|(key, what)| {
            let key = *key;
            let cap: mock_table::Cell<'_> = Box::new(move |ui: &mut Ui| {
                keycap(ui, key);
            });
            vec![cap, mock_table::muted_owned(t(what))]
        })
        .collect();
    mock_table::table(ui, &[Width::Fixed(97.0), Width::Rest], None, rows);
}

/// A note over the whole width with the mock's icon at its left.
fn icon_note(ui: &mut Ui, kind: NoteKind, text: &str) {
    let icon = match kind {
        NoteKind::Ok => Icon::Check,
        NoteKind::Warn | NoteKind::Bad => Icon::Alert,
        NoteKind::Info => Icon::Info,
        NoteKind::Ai => Icon::Spark,
    };
    note_with_icon(ui, kind, icon, |ui, ink| {
        ui.add(egui::Label::new(para_text(text, TEXT_BODY, ink)).wrap());
    });
}

/// One labelled single-line field with its hint under it.
pub(crate) fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str, focus: bool) {
    let tk = tokens(ui);
    ui.label(RichText::new(label).size(TEXT_META).color(tk.text_2));
    let edit = egui::TextEdit::singleline(text)
        .font(egui::FontId::proportional(TEXT_INPUT))
        .align(egui::Align2::LEFT_CENTER)
        .min_size(egui::vec2(0.0, FIELD_HEIGHT))
        .desired_width(ui.available_width());
    let response = a11y::text_edit(ui, label, edit);
    if focus {
        response.request_focus();
    }
    ui.label(RichText::new(hint).size(TEXT_META).color(tk.text_3));
    ui.add_space(10.0);
}

/// The open form; returns whether Save, Close and Delete were clicked.
fn draw_form(ui: &mut Ui, form: &mut Form, error: Option<&str>, focus: bool) -> (bool, bool, bool) {
    let altering = matches!(form, Form::Alter(_));
    match form {
        Form::New(f) => draw_new_fields(ui, f, "currencies.new.title", focus),
        Form::Rates(f) => draw_rates_fields(ui, f, focus),
        Form::Ledger(f) => draw_ledger_fields(ui, f, focus),
        Form::Alter(f) => draw_new_fields(ui, &mut f.fields, "currencies.alter.title", focus),
        Form::Adjust(f) => draw_adjust_fields(ui, f, focus),
        Form::Bills(f) => bills::draw_bills_fields(ui, f, focus),
        Form::Class(f) => class::draw_class_fields(ui, f, focus),
    }
    if let Some(error) = error {
        icon_note(ui, NoteKind::Bad, error);
        ui.add_space(8.0);
    }
    let (mut save, mut close, mut delete) = (false, false, false);
    ui.horizontal(|ui| {
        save = button(
            ui,
            &t("currencies.btn.save"),
            Some("Ctrl+A"),
            ButtonKind::Primary,
        )
        .clicked();
        close = button(
            ui,
            &t("currencies.btn.close"),
            Some("Esc"),
            ButtonKind::Secondary,
        )
        .clicked();
        if altering {
            delete = button(
                ui,
                &t("currencies.btn.delete"),
                Some("Alt+D"),
                ButtonKind::Secondary,
            )
            .clicked();
        }
    });
    (save, close, delete)
}

/// The new currency form's fields, in the help page's order.
fn draw_new_fields(ui: &mut Ui, f: &mut NewForm, heading: &str, focus: bool) {
    title(ui, &t(heading));
    let fields: [(&mut String, &str, &str); 9] = [
        (
            &mut f.symbol,
            "currencies.new.symbol",
            "currencies.hint.symbol",
        ),
        (
            &mut f.formal_name,
            "currencies.new.formal_name",
            "currencies.hint.formal_name",
        ),
        (&mut f.iso_code, "currencies.new.iso", "currencies.hint.iso"),
        (
            &mut f.decimal_places,
            "currencies.new.places",
            "currencies.hint.places",
        ),
        (
            &mut f.millions,
            "currencies.new.millions",
            "currencies.hint.yes_no",
        ),
        (
            &mut f.suffix,
            "currencies.new.suffix",
            "currencies.hint.yes_no",
        ),
        (
            &mut f.space,
            "currencies.new.space",
            "currencies.hint.yes_no",
        ),
        (&mut f.word, "currencies.new.word", "currencies.hint.word"),
        (
            &mut f.words_decimal_places,
            "currencies.new.words_places",
            "currencies.hint.words_places",
        ),
    ];
    for (at, (text, label, hint)) in fields.into_iter().enumerate() {
        field(ui, &t(label), text, &t(hint), focus && at == 0);
    }
}

/// The rates of exchange form's fields.
fn draw_rates_fields(ui: &mut Ui, f: &mut RatesForm, focus: bool) {
    title(ui, &t("currencies.rates.title"));
    let fields: [(&mut String, &str, &str); 6] = [
        (
            &mut f.currency,
            "currencies.rates.currency",
            "currencies.hint.currency",
        ),
        (&mut f.date, "currencies.rates.date", "currencies.hint.date"),
        (&mut f.standard, "currencies.new.std", "currencies.hint.std"),
        (
            &mut f.selling,
            "currencies.new.selling",
            "currencies.hint.may_be_empty",
        ),
        (
            &mut f.buying,
            "currencies.new.buying",
            "currencies.hint.may_be_empty",
        ),
        (
            &mut f.tt_buying,
            "currencies.new.tt_buying",
            "currencies.hint.tt_buying",
        ),
    ];
    for (at, (text, label, hint)) in fields.into_iter().enumerate() {
        field(ui, &t(label), text, &t(hint), focus && at == 1);
    }
}

/// The ledger currency form's fields.
fn draw_ledger_fields(ui: &mut Ui, f: &mut LedgerForm, focus: bool) {
    title(ui, &t("currencies.ledger.title"));
    let fields: [(&mut String, &str, &str); 4] = [
        (
            &mut f.ledger,
            "currencies.ledger.ledger",
            "currencies.hint.ledger",
        ),
        (
            &mut f.currency,
            "currencies.rates.currency",
            "currencies.hint.currency",
        ),
        (
            &mut f.opening,
            "currencies.ledger.opening",
            "currencies.hint.opening",
        ),
        (
            &mut f.side,
            "currencies.ledger.side",
            "currencies.hint.side",
        ),
    ];
    for (at, (text, label, hint)) in fields.into_iter().enumerate() {
        field(ui, &t(label), text, &t(hint), focus && at == 0);
    }
}

/// The forex adjustment form's fields: the date and the forex gain/loss ledger.
fn draw_adjust_fields(ui: &mut Ui, f: &mut AdjustForm, focus: bool) {
    title(ui, &t("currencies.adjust.title"));
    let fields: [(&mut String, &str, &str); 2] = [
        (
            &mut f.date,
            "currencies.rates.date",
            "currencies.hint.adjust_date",
        ),
        (
            &mut f.ledger,
            "currencies.adjust.ledger",
            "currencies.hint.adjust_ledger",
        ),
    ];
    for (at, (text, label, hint)) in fields.into_iter().enumerate() {
        field(ui, &t(label), text, &t(hint), focus && at == 0);
    }
}

impl Screen for CurrenciesScreen {
    fn title(&self, _tr: &crate::i18n::Tr) -> String {
        t("currencies.title")
    }

    fn subtitle(&self, _tr: &crate::i18n::Tr) -> Option<String> {
        Some(t("currencies.sub"))
    }

    fn key_bar_name(&self, _tr: &crate::i18n::Tr) -> String {
        match &self.form {
            Some(Form::New(_)) => t("currencies.new.title"),
            Some(Form::Rates(_)) => t("currencies.rates.title"),
            Some(Form::Ledger(_)) => t("currencies.ledger.title"),
            Some(Form::Alter(_)) => t("currencies.alter.title"),
            Some(Form::Adjust(_)) => t("currencies.adjust.title"),
            Some(Form::Bills(_)) => t("currencies.bills.title"),
            Some(Form::Class(_)) => t("currencies.class.title"),
            None => t("currencies.title"),
        }
    }

    fn keys(&self, _tr: &crate::i18n::Tr) -> Vec<KeyHint> {
        match &self.form {
            Some(Form::Alter(_)) => vec![
                KeyHint::new("Ctrl+A", t("currencies.kb.save")),
                KeyHint::new("Tab", t("currencies.kb.next")),
                KeyHint::new("Alt+D", t("currencies.kb.delete")),
                KeyHint::new("Esc", t("currencies.kb.close")),
            ],
            Some(
                Form::New(_)
                | Form::Rates(_)
                | Form::Ledger(_)
                | Form::Adjust(_)
                | Form::Bills(_)
                | Form::Class(_),
            ) => vec![
                KeyHint::new("Ctrl+A", t("currencies.kb.save")),
                KeyHint::new("Tab", t("currencies.kb.next")),
                KeyHint::new("Esc", t("currencies.kb.close")),
            ],
            None => vec![
                KeyHint::new("J / K", t("currencies.kb.move")),
                KeyHint::new("Enter", t("currencies.kb.alter")),
                KeyHint::new("Alt+C", t("currencies.kb.new")),
                KeyHint::new("Ctrl+Enter", t("currencies.kb.rates")),
                KeyHint::new("Alt+L", t("currencies.kb.ledger")),
                KeyHint::new("Alt+J", t("currencies.kb.adjust")),
                KeyHint::new("Alt+B", t("currencies.kb.bills")),
                KeyHint::new("Alt+V", t("currencies.kb.class")),
            ],
        }
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        self.currencies()
            .get(self.selected)
            .map(|c| format!("{} {}", c.symbol, c.formal_name))
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        let worker = ctx.api.as_ref();
        if let Some(w) = worker {
            self.tick(w);
        }
        if self.is_busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        self.handle_keys(ui, worker);
        if let (CurrenciesState::Ready(read), Some(Form::Bills(form))) =
            (&self.state, &mut self.form)
        {
            form.fill(&read.opening_bills);
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.draw(ui, worker);
            });
        ScreenAction::Stay
    }
}
