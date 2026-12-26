//! The TDS and TCS screen, laid out as the mock's `tds.*` states (`design/mock-v2/index.html`,
//! `SCREENS.tds`): the deductions not yet paid, the stat payment with its challan, the data of the
//! quarterly return, and the company's deductor details with the ledgers' roles.
//!
//! Every figure is the engine's ([`ledgerly_api::Api::tds_outstandings`],
//! [`ledgerly_api::Api::stat_payment_draft`], [`ledgerly_api::Api::quarterly_return`]). The screen
//! only lists them. A company with no deductor details for the tax sees why, and no figure.
//! Ctrl+E on the quarterly return asks the questions the books do not answer, and the engine
//! writes the statement file for the validation utility ([`ledgerly_api::Api::statement_file`]);
//! the screen only saves its text where the user chooses.

mod draw;
mod fetch;

use egui::Ui;
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::deposit::DepositDetails;
use ledgerly_api::tds::masters::{
    DeductorDetails, DeductorIncomeTax, GovernmentDetails, ReceiptCollection, TcsSurchargeAnswer,
};
use ledgerly_api::tds::payment::{ChallanDetails, ChequeDetails, StatPayment};
use ledgerly_api::tds::payment::{bsr_problem, challan_field_problem, challan_number_problem};
use ledgerly_api::tds::rules::statement::GovernmentCategory;
use ledgerly_api::tds::rules::{
    DeducteeType, NonResidentAnswers, PayeeAge, SurchargeBand, TcsNature, TdsNature,
};
use ledgerly_api::tds::rules::{DeductorOffice, DeductorStatus, Regime};
use ledgerly_api::tds::statement::{StatementFile, StatementOptions};
use ledgerly_core::{Date, FinancialYear, LedgerId, Outcome, Paise, StateCode};

pub(crate) use draw::total_line;
pub use fetch::{
    AgeKind, PayRequest, RoleKind, RolePick, RoleRow, TdsData, TdsFeed, last_quarter, month_of,
    quarter_after, quarter_before, running_quarter,
};

use crate::i18n::Tr;
use crate::screens::voucher_entry::{format_entry_date, parse_entry_date};
use crate::screens::wire::{Done, Latest};
use crate::{AppCtx, Screen, ScreenAction};

/// The tabs of the screen, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TdsTab {
    /// Deductions not yet paid (1).
    Outstandings,
    /// The stat payment (2).
    Payment,
    /// The quarterly return data (3).
    Return,
    /// The deductor details and the ledgers' roles (4).
    Details,
    /// Challan reconciliation of the stat payments (5).
    Challans,
}

impl TdsTab {
    const ALL: [TdsTab; 5] = [
        TdsTab::Outstandings,
        TdsTab::Payment,
        TdsTab::Return,
        TdsTab::Details,
        TdsTab::Challans,
    ];

    fn index(self) -> usize {
        match self {
            TdsTab::Outstandings => 0,
            TdsTab::Payment => 1,
            TdsTab::Return => 2,
            TdsTab::Details => 3,
            TdsTab::Challans => 4,
        }
    }
}

/// The fields of the stat payment, as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaymentForm {
    /// First day of the deductions paid for, `dd-mm-yyyy`.
    pub from: String,
    /// Last day of the deductions paid for.
    pub to: String,
    /// The bank, by its place in the list of banks.
    pub bank: usize,
    /// The payment date.
    pub date: String,
    /// The transaction type of the payment from the bank, as typed (round s32).
    pub mode: String,
    /// The cheque or transfer reference number.
    pub inst_no: String,
    /// The instrument date, `dd-mm-yyyy`.
    pub inst_date: String,
    /// BSR code.
    pub bsr: String,
    /// Challan serial number.
    pub number: String,
    /// Challan date.
    pub challan_date: String,
    /// What the challan deposits beside the tax (round s110).
    pub deposit: DepositForm,
}

/// What a challan deposits beside the tax, as typed: the ledger debited with it, the interest and
/// the late-filing fee in whole rupees.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DepositForm {
    /// The ledger, by name.
    pub ledger: String,
    /// Interest; empty when not answered.
    pub interest: String,
    /// Fee.
    pub fee: String,
}

/// The challan details of one stat payment, as typed on the Challans tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChallanForm {
    /// The payment voucher.
    pub payment: ledgerly_core::VoucherId,
    /// Its number, as the form's title shows it.
    pub label: String,
    /// BSR code.
    pub bsr: String,
    /// Challan serial number.
    pub number: String,
    /// Challan date, `dd-mm-yyyy`.
    pub date: String,
    /// Cheque or demand draft number; empty when paid by transfer.
    pub cheque: String,
    /// Cheque or demand draft date.
    pub cheque_date: String,
    /// What the challan deposits beside the tax (round s110).
    pub deposit: DepositForm,
    /// The deposit details the payment holds, so an unchanged form does not alter the voucher.
    held: Option<DepositDetails>,
    /// The BSR code and challan number the payment holds: kept as they are, whatever their
    /// lengths, until they are changed (round s111).
    held_challan: (String, String),
    /// The BSR code field is still to take the keyboard, as the form opens.
    focus: bool,
}

/// The details `form` describes: `None` when nothing is typed, `Err` with the key of what is
/// wrong. One ledger takes the rounding, the interest and the fee.
fn read_deposit(
    form: &DepositForm,
    data: &TdsData,
) -> Result<Option<DepositDetails>, &'static str> {
    let ledger = form.ledger.trim();
    let ledger = if ledger.is_empty() {
        None
    } else {
        let id = data
            .names
            .iter()
            .find(|(_, name)| name.trim().to_lowercase() == ledger.to_lowercase())
            .map(|(id, _)| *id);
        Some(id.ok_or("tds.dep.no_ledger")?)
    };
    let rupees = |text: &str| {
        let text = text.trim().replace(',', "");
        if text.is_empty() {
            return Ok(None);
        }
        text.parse::<u32>()
            .ok()
            .and_then(|r| i64::from(r).checked_mul(100))
            .map(|p| Some(Paise::new(p)))
            .ok_or("tds.dep.bad_amount")
    };
    let details = DepositDetails {
        rounding_ledger: ledger,
        interest: rupees(&form.interest)?,
        fee: rupees(&form.fee)?,
        charges_ledger: ledger,
    };
    Ok((details != DepositDetails::default()).then_some(details))
}

/// `details` as the form shows them.
fn deposit_form(details: Option<&DepositDetails>, data: &TdsData) -> DepositForm {
    let Some(d) = details else {
        return DepositForm::default();
    };
    let rupees = |p: Option<Paise>| p.map_or_else(String::new, |p| (p.get() / 100).to_string());
    DepositForm {
        ledger: d
            .charges_ledger
            .or(d.rounding_ledger)
            .and_then(|id| data.names.get(&id).cloned())
            .unwrap_or_default(),
        interest: rupees(d.interest),
        fee: rupees(d.fee),
    }
}

/// Which stat payments the Challans tab lists (F8 switches).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Listed {
    /// Those whose challan is not filled.
    Pending,
    /// Every payment.
    All,
}

/// The role form open on a ledger of the details tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleForm {
    /// The ledger.
    pub ledger: LedgerId,
    /// Its name, as the form's title shows it.
    pub name: String,
    /// The choices of the lists.
    pub pick: RolePick,
    /// The list the arrow keys move in: 0 the role, 1 the type or nature.
    pub list: usize,
    /// A TDS deductee's age, as the age list shows it.
    pub age: AgeKind,
    /// The date of birth as typed (dd-mm-yyyy), read when `age` is [`AgeKind::BornOn`].
    pub born: String,
}

/// The deductor details, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetailsForm {
    /// TAN.
    pub tan: String,
    /// The deductor type.
    pub status: DeductorStatus,
    /// Government office or other.
    pub office: DeductorOffice,
    /// Person responsible.
    pub name: String,
    /// That person's designation.
    pub designation: String,
    /// TAN registration number.
    pub tan_registration: String,
    /// Income tax circle/ward.
    pub circle_ward: String,
    /// The person responsible's "Son/daughter of".
    pub parent: String,
    /// Branch or division, for the statement file.
    pub branch: String,
    /// The deductor's e-mail.
    pub email: String,
    /// The deductor's country calling code.
    pub phone_country: String,
    /// The deductor's telephone number.
    pub phone: String,
    /// The responsible person's PAN.
    pub responsible_pan: String,
    /// The responsible person's address, one line per address line.
    pub responsible_address: String,
    /// The responsible person's state, as its two-digit GST state code.
    pub responsible_state: String,
    /// The responsible person's PIN code.
    pub responsible_pin: String,
    /// The responsible person's e-mail.
    pub responsible_email: String,
    /// The responsible person's country calling code.
    pub responsible_phone_country: String,
    /// The responsible person's mobile number.
    pub responsible_mobile: String,
    /// TDS: whether the company is a buyer for purchase of goods in the current financial
    /// year; `None` while not answered.
    pub buyer: Option<bool>,
    /// TDS: whether the company is a bank, a co-operative bank or a post office.
    pub bank: bool,
    /// TCS: whether the company is a seller for TCS on the sale of goods in the current
    /// financial year; `None` while not answered.
    pub seller: Option<bool>,
    /// A Government office: whether it deposits with an income-tax challan (`Some(true)`) or
    /// without one (`Some(false)`); `None` while not answered.
    pub government_challan: Option<bool>,
    /// A Government office's statement fields (round s62).
    pub government: GovernmentForm,
}

/// What the statement file of a Government office adds, as typed (round s62).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GovernmentForm {
    /// Annexure 4 category; `None` while not answered.
    pub category: Option<GovernmentCategory>,
    /// The State of a State category, as its two-digit GST state code.
    pub state: String,
    /// Annexure 3 ministry code.
    pub ministry: String,
    /// The ministry's name, for code 99.
    pub ministry_other: String,
    /// PAO code.
    pub pao_code: String,
    /// PAO registration number.
    pub pao_registration: String,
    /// DDO code.
    pub ddo_code: String,
    /// DDO registration number.
    pub ddo_registration: String,
    /// AIN of the PAO, TO or CDDO.
    pub ain: String,
}

impl Default for DetailsForm {
    fn default() -> Self {
        Self {
            tan: String::new(),
            status: DeductorStatus::NotIndividualHuf,
            office: DeductorOffice::Other,
            name: String::new(),
            designation: String::new(),
            tan_registration: String::new(),
            circle_ward: String::new(),
            parent: String::new(),
            branch: String::new(),
            email: String::new(),
            phone_country: String::new(),
            phone: String::new(),
            responsible_pan: String::new(),
            responsible_address: String::new(),
            responsible_state: String::new(),
            responsible_pin: String::new(),
            responsible_email: String::new(),
            responsible_phone_country: String::new(),
            responsible_mobile: String::new(),
            buyer: None,
            bank: false,
            seller: None,
            government_challan: None,
            government: GovernmentForm::default(),
        }
    }
}

impl DetailsForm {
    /// The form filled from stored details, with the buyer answer for the financial year
    /// starting in `year`.
    fn from_details(d: &DeductorDetails, year: Option<i32>) -> Self {
        let c = &d.statement;
        Self {
            tan: d.tan.clone(),
            status: d.status,
            office: d.office,
            name: d.responsible_name.clone(),
            designation: d.responsible_designation.clone(),
            tan_registration: d.income_tax.tan_registration.clone(),
            circle_ward: d.income_tax.circle_ward.clone(),
            parent: d.income_tax.responsible_parent.clone(),
            branch: c.branch.clone(),
            email: c.email.clone(),
            phone_country: c.phone_country.clone(),
            phone: c.phone.clone(),
            responsible_pan: c.responsible_pan.clone(),
            responsible_address: c.responsible_address.join("\n"),
            responsible_state: c
                .responsible_state
                .map_or_else(String::new, |s| format!("{:02}", s.get())),
            responsible_pin: c.responsible_pin.clone(),
            responsible_email: c.responsible_email.clone(),
            responsible_phone_country: c.responsible_phone_country.clone(),
            responsible_mobile: c.responsible_mobile.clone(),
            buyer: year.and_then(|y| d.buyer_years.get(&y).copied()),
            bank: d.bank,
            seller: year.and_then(|y| d.seller_years.get(&y).copied()),
            government_challan: d.government_challan,
            government: GovernmentForm {
                category: d.government.category,
                state: d
                    .government
                    .state
                    .map_or_else(String::new, |s| format!("{:02}", s.get())),
                ministry: d.government.ministry.clone(),
                ministry_other: d.government.ministry_other.clone(),
                pao_code: d.government.pao_code.clone(),
                pao_registration: d.government.pao_registration.clone(),
                ddo_code: d.government.ddo_code.clone(),
                ddo_registration: d.government.ddo_registration.clone(),
                ain: d.government.ain.clone(),
            },
        }
    }
}

/// The state a typed two-digit GST state code names: `Ok(None)` when empty, `Err(())` when it
/// is not a state code.
fn typed_state(text: &str) -> Result<Option<StateCode>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let code: u8 = text.parse().map_err(|_| ())?;
    StateCode::new(code).map(Some).map_err(|_| ())
}

/// One question of the statement form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Question {
    /// A regular statement was filed for an earlier quarter.
    Earlier,
    /// The deductor's address changed since the last return (Forms 26Q and 27EQ).
    Address,
    /// The responsible person's address changed (Forms 26Q and 27EQ).
    ResponsibleAddress,
    /// TCS: every collectee is resident, the opted-out ones marked; Form 27Q or 144: the
    /// opting-out answers are given for every deductee.
    Confirm,
    /// TCS or Form 27Q / 144: the party at this place of [`StatementQuestions::opted_out`]
    /// opted out of the new tax regime.
    OptedOut(usize),
}

/// One challan's income-tax, surcharge and cess as the challan shows them, typed in rupees: the
/// Form 27Q file asks them (CD fields 22 to 24) and the books do not hold them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitInput {
    /// The payment voucher.
    pub payment: ledgerly_core::VoucherId,
    /// The challan number, or the payment's number when none is entered.
    pub label: String,
    /// The payment date.
    pub date: Date,
    /// Income-tax, as typed.
    pub income_tax: String,
    /// Surcharge, as typed.
    pub surcharge: String,
    /// Health and Education Cess, as typed.
    pub cess: String,
}

/// Rupees typed with at most two places, as paise; `None` for anything else, a negative included.
fn typed_rupees(text: &str) -> Option<ledgerly_core::Paise> {
    let d: ledgerly_core::Decimal = text.trim().replace(',', "").parse().ok()?;
    if d.is_sign_negative() || d.round_dp(2) != d {
        return None;
    }
    let paise = d.checked_mul(ledgerly_core::Decimal::from(100))?;
    i64::try_from(paise).ok().map(ledgerly_core::Paise::new)
}

/// Which rows the TDS quarterly return tab shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReturnView {
    /// Form 26Q (Form 140): sums to residents.
    Residents,
    /// Form 27Q (Form 144): sums to parties outside India.
    Abroad,
}

impl ReturnView {
    /// The other list, for N.
    const fn other(self) -> Self {
        match self {
            Self::Residents => Self::Abroad,
            Self::Abroad => Self::Residents,
        }
    }
}

/// Whether a form just opened still has to be scrolled into view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reveal {
    /// Its next frame scrolls it into view.
    Pending,
    /// It was scrolled into view, or there is none.
    Shown,
}

/// The answers to the questions the statement file asks that the books do not answer, as
/// typed and chosen. A yes or no is `None` until answered.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a separate yes/no the form or the command takes"
)]
pub struct StatementQuestions {
    /// File sequence number, as typed.
    pub sequence: String,
    /// A regular statement was filed for an earlier quarter.
    pub earlier_regular: Option<bool>,
    /// Its token number, as typed.
    pub previous_token: String,
    /// The deductor's address changed (asked for Forms 26Q and 27EQ only).
    pub address_changed: Option<bool>,
    /// The responsible person's address changed (asked for Forms 26Q and 27EQ only).
    pub responsible_address_changed: Option<bool>,
    /// TCS: every collectee is resident in India.
    pub collectees_confirmed: Option<bool>,
    /// TCS: each collectee of the quarter, by name, and whether it opted out of the new tax
    /// regime.
    pub opted_out: Vec<(LedgerId, String, Option<bool>)>,
    /// Form 27Q: each challan's split, typed.
    pub splits: Vec<SplitInput>,
    /// Forms 26Q and 140: also give the sums within the limit (remark Y). Not a question the
    /// file asks: unticked, they are left out.
    pub within_limit: bool,
    /// The form asks the address questions (the 1961 Act's forms).
    ask_addresses: bool,
    /// The form is for TCS.
    tcs: bool,
    /// The form is Form 27Q or Form 144 (sums to non-residents).
    deductees: bool,
    /// The question the arrow keys answer, by its place in [`StatementQuestions::questions`].
    at: usize,
}

impl StatementQuestions {
    /// The questions in the order the form shows them.
    fn questions(&self) -> Vec<Question> {
        let mut out = vec![Question::Earlier];
        if self.ask_addresses {
            out.extend([Question::Address, Question::ResponsibleAddress]);
        }
        if self.tcs || self.deductees {
            out.push(Question::Confirm);
            out.extend((0..self.opted_out.len()).map(Question::OptedOut));
        }
        out
    }

    /// The answer to `q`.
    fn answer(&self, q: Question) -> Option<bool> {
        match q {
            Question::Earlier => self.earlier_regular,
            Question::Address => self.address_changed,
            Question::ResponsibleAddress => self.responsible_address_changed,
            Question::Confirm => self.collectees_confirmed,
            Question::OptedOut(i) => self.opted_out.get(i).and_then(|c| c.2),
        }
    }

    /// Answers `q`.
    fn set(&mut self, q: Question, yes: bool) {
        match q {
            Question::Earlier => self.earlier_regular = Some(yes),
            Question::Address => self.address_changed = Some(yes),
            Question::ResponsibleAddress => self.responsible_address_changed = Some(yes),
            Question::Confirm => self.collectees_confirmed = Some(yes),
            Question::OptedOut(i) => {
                if let Some(c) = self.opted_out.get_mut(i) {
                    c.2 = Some(yes);
                }
            }
        }
    }

    /// The engine's options, when every question is answered and the sequence is a number.
    fn options(&self) -> Result<StatementOptions, &'static str> {
        let qs = self.questions();
        if qs.iter().any(|q| self.answer(*q).is_none()) {
            return Err("tds.stmt.answer");
        }
        let sequence: u32 = match self.sequence.trim().parse() {
            Ok(n) if n >= 1 => n,
            Ok(_) | Err(_) => return Err("tds.stmt.bad_sequence"),
        };
        let token = self.previous_token.trim();
        let mut challan_splits = std::collections::BTreeMap::new();
        for c in &self.splits {
            let (Some(income_tax), Some(surcharge), Some(cess)) = (
                typed_rupees(&c.income_tax),
                typed_rupees(&c.surcharge),
                typed_rupees(&c.cess),
            ) else {
                return Err("tds.stmt.bad_split");
            };
            challan_splits.insert(
                c.payment,
                ledgerly_api::tds::statement::ChallanSplit {
                    income_tax,
                    surcharge,
                    cess,
                },
            );
        }
        let confirmed = self.collectees_confirmed == Some(true);
        Ok(StatementOptions {
            sequence,
            earlier_regular: self.earlier_regular == Some(true),
            previous_token: (!token.is_empty()).then(|| token.to_owned()),
            address_changed: self.address_changed == Some(true),
            responsible_address_changed: self.responsible_address_changed == Some(true),
            collectees_confirmed: self.tcs && confirmed,
            deductees_confirmed: self.deductees && confirmed,
            challan_splits,
            within_limit: self.within_limit && !self.tcs && !self.deductees,
            opted_out: self
                .opted_out
                .iter()
                .filter(|c| c.2 == Some(true))
                .map(|c| c.0)
                .collect(),
        })
    }
}

/// A key or click the screen acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmd {
    /// The working of vouchers saved without one was asked for.
    Imported,
    /// 1 to 4: that tab.
    Tab(TdsTab),
    /// T: switch between TDS and TCS.
    Toggle,
    /// Ctrl+Enter: the details tab.
    Alter,
    /// Ctrl+A: post the payment, or save the details.
    Save,
    /// A deductor type was clicked.
    SetStatus(DeductorStatus),
    /// An office was clicked.
    SetOffice(DeductorOffice),
    /// A buyer answer was clicked (`None`: not answered).
    SetBuyer(Option<bool>),
    /// A bank answer was clicked.
    SetBank(bool),
    /// A seller answer was clicked (`None`: not answered).
    SetSeller(Option<bool>),
    /// A Government office's deposit answer was clicked (`None`: not answered).
    SetGovernmentChallan(Option<bool>),
    /// A Government office's category was clicked (`None`: not answered).
    SetGovernmentCategory(Option<GovernmentCategory>),
    /// A buyer's answer for TCS at receipt was clicked on the role form.
    SetSaleOfGoods(ReceiptCollection),
    /// The role form's specified-person answer for 2024-25.
    SetNonFiler(Option<bool>),
    /// Whether the deductee's transporter's declaration is held for the year.
    SetTransporter(bool),
    /// The role form's specified-person answer for 2023-24.
    SetNonFiler2023(Option<bool>),
    /// The role form's answers for a party outside India, with one of them changed.
    SetNonResident(NonResidentAnswers),
    /// A TCS buyer's answer to whether the year's sums stay within the first surcharge
    /// threshold (`None`: not answered).
    SetTcsWithin(Option<bool>),
    /// A TCS buyer's band past the first threshold (`None`: not answered).
    SetTcsBand(Option<SurchargeBand>),
    /// A TCS buyer's answer to whether it has a permanent establishment in India (`None`: not
    /// answered).
    SetPermanentEstablishment(Option<bool>),
    /// An age kind of the role form was clicked.
    SetAge(AgeKind),
    /// Up arrow, this many times.
    Up(usize),
    /// Down arrow, this many times.
    Down(usize),
    /// Enter: the role form of the ledger, or the challan form of the payment, on the cursor.
    Open,
    /// Tab on the role form: the other list.
    NextList,
    /// A choice of the role form was clicked: the list and the place in it.
    Pick(usize, usize),
    /// F8 on the Challans tab: every payment, or the pending ones.
    ShowAll,
    /// Alt+R: enter the challan details.
    Reconcile,
    /// Ctrl+E on the quarterly return: the statement form.
    Statement,
    /// On the quarterly return, Page Down (`true`), the quarter after, up to the running one, or
    /// Page Up, the quarter before.
    Quarter(bool),
    /// N on the TDS quarterly return: the Form 27Q (144) rows, or back to Form 26Q (140).
    Abroad,
    /// A choice of the statement form was clicked: the question's place and yes or no.
    Answer(usize, bool),
    /// Esc: close the open form, or back.
    Back,
}

/// What a post or save came back with.
type ActionReply = Result<String, ActionRefused>;

/// Why a post or save was refused.
#[derive(Debug)]
struct ActionRefused {
    text: String,
    /// The role as it is stored, when a role was saved and only the answers after it were not.
    role: Option<RolePick>,
}

impl From<String> for ActionRefused {
    fn from(text: String) -> Self {
        Self { text, role: None }
    }
}

/// The TDS and TCS screen.
pub struct TdsScreen {
    /// Esc on typed text asks first.
    typed: crate::ui::leave::Typed,
    /// The report date.
    today: Date,
    /// TDS or TCS.
    tax: TaxKind,
    /// The tab on show.
    tab: TdsTab,
    /// What the engine said.
    feed: TdsFeed,
    /// The read in flight.
    call: Latest<TdsFeed>,
    /// A read is wanted.
    wanted: bool,
    /// The post or save in flight.
    action: Latest<ActionReply>,
    /// The stat payment form as its payment went out, until the answer.
    posting: Option<PaymentForm>,
    /// The stat payment fields.
    form: PaymentForm,
    /// The form has its first values.
    form_seeded: bool,
    /// The details fields.
    details: DetailsForm,
    /// The stored details `details` was filled from.
    details_opened: Option<Box<DeductorDetails>>,
    /// The role the role form opened on.
    role_opened: Option<RolePick>,
    /// The details have their first values.
    details_seeded: bool,
    /// The challan form open on the Challans tab.
    challan_form: Option<ChallanForm>,
    /// The ledger on the cursor of the details tab.
    role_row: usize,
    /// The role form open on the details tab.
    role_form: Option<RoleForm>,
    /// The payment on the cursor of the Challans tab.
    challan_row: usize,
    /// Which payments the Challans tab lists.
    listed: Listed,
    /// What the last action said, and whether it went wrong.
    notice: Option<(String, bool)>,
    /// The statement form open on the quarterly return.
    statement_form: Option<StatementQuestions>,
    /// The statement form was just opened: its first frame scrolls it into view, as the mock's
    /// `tds.statement*` states show it (round s31).
    statement_scroll: Reveal,
    /// Which rows the TDS quarterly return shows.
    view: ReturnView,
    /// The tax year and quarter the return tab shows.
    quarter: (i32, u8),
    /// The statement file in the making: the file, or why it was refused.
    statement: Latest<Result<StatementFile, String>>,
    /// The strings of the current language.
    tr: Tr,
}

impl TdsScreen {
    /// The screen for TDS, reporting on `today`.
    #[must_use]
    pub fn new(today: Date) -> Self {
        Self {
            typed: crate::ui::leave::Typed::default(),
            today,
            tax: TaxKind::Tds,
            tab: TdsTab::Outstandings,
            feed: TdsFeed::Loading,
            call: Latest::default(),
            wanted: true,
            action: Latest::default(),
            posting: None,
            form: PaymentForm::default(),
            form_seeded: false,
            details: DetailsForm::default(),
            details_opened: None,
            role_opened: None,
            details_seeded: false,
            challan_form: None,
            role_row: 0,
            role_form: None,
            challan_row: 0,
            listed: Listed::Pending,
            notice: None,
            statement_form: None,
            statement_scroll: Reveal::Shown,
            view: ReturnView::Residents,
            quarter: last_quarter(today),
            statement: Latest::default(),
            tr: crate::i18n::current(),
        }
    }

    /// What the engine said last.
    #[must_use]
    pub fn feed(&self) -> &TdsFeed {
        &self.feed
    }

    /// The tab on show.
    #[must_use]
    pub fn tab(&self) -> TdsTab {
        self.tab
    }

    /// The stat payment fields.
    #[must_use]
    pub fn form(&self) -> &PaymentForm {
        &self.form
    }

    /// The stat payment fields, to type into.
    pub fn form_mut(&mut self) -> &mut PaymentForm {
        &mut self.form
    }

    /// The deductor details fields.
    #[must_use]
    pub fn details(&self) -> &DetailsForm {
        &self.details
    }

    /// The open statement form, to answer.
    pub fn statement_form_mut(&mut self) -> Option<&mut StatementQuestions> {
        self.statement_form.as_mut()
    }

    /// The deductor details fields, to type into.
    pub fn details_mut(&mut self) -> &mut DetailsForm {
        &mut self.details
    }

    /// The open challan form, to type into.
    pub fn challan_form_mut(&mut self) -> Option<&mut ChallanForm> {
        self.challan_form.as_mut()
    }

    /// The company is a Government office that deposits by book entry (round s62): its
    /// challan form asks for the transfer voucher's Form 24G receipt number and DDO serial
    /// number. False until the details are read.
    #[must_use]
    pub fn book_entry(&self) -> bool {
        match &self.feed {
            TdsFeed::Ready(data) => is_book_entry(&data.details),
            TdsFeed::NotEnabled { .. } | TdsFeed::Loading | TdsFeed::Failed(_) => false,
        }
    }

    /// The open role form.
    #[must_use]
    pub fn role_form(&self) -> Option<&RoleForm> {
        self.role_form.as_ref()
    }

    /// The open role form, to type in.
    pub fn role_form_mut(&mut self) -> Option<&mut RoleForm> {
        self.role_form.as_mut()
    }

    /// What the last post or save said.
    #[must_use]
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(t, _)| t.as_str())
    }

    /// Whether a call is running or wanted, or the first answer has not come.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.wanted
            || self.call.is_pending()
            || self.action.is_pending()
            || self.statement.is_pending()
            || matches!(self.feed, TdsFeed::Loading)
    }

    fn fy(&self) -> Option<FinancialYear> {
        FinancialYear::april(fetch::year_of(self.today)).ok()
    }

    fn date(&self, text: &str) -> Option<Date> {
        parse_entry_date(text, self.fy()?).ok()
    }

    /// The payment the form describes, when its dates read, a bank is chosen and its
    /// transaction type reads.
    fn request(&self) -> Option<PayRequest> {
        let TdsFeed::Ready(data) = &self.feed else {
            return None;
        };
        Some(PayRequest {
            from: self.date(&self.form.from)?,
            to: self.date(&self.form.to)?,
            bank: data.banks.get(self.form.bank)?.0,
            date: self.date(&self.form.date)?,
            instrument: self.instrument().ok()?,
            deposit: read_deposit(&self.form.deposit, data).ok()?,
        })
    }

    /// The bank allocation the form's three fields describe (round s32).
    fn instrument(
        &self,
    ) -> Result<ledgerly_api::PaymentInstrument, crate::screens::paid_from::InstrumentProblem> {
        crate::screens::paid_from::read_instrument(
            &self.form.mode,
            &self.form.inst_no,
            &self.form.inst_date,
            |text| self.date(text),
        )
    }

    /// What the form still needs before it describes a payment: the transaction type or a
    /// readable Inst date when only those are wrong, else the dates and the bank.
    pub(super) fn form_problem(&self) -> String {
        if let Err(problem) = self.instrument() {
            return self.tr.t(problem.key());
        }
        if let TdsFeed::Ready(data) = &self.feed
            && let Err(key) = read_deposit(&self.form.deposit, data)
        {
            return self.tr.t(key);
        }
        self.tr.t("tds.pay.bad_form")
    }

    /// First values: the month of the oldest pending deduction, the first bank, today; and the
    /// stored deductor details.
    fn seed(&mut self) {
        match &self.feed {
            TdsFeed::Ready(data) => {
                if !self.form_seeded {
                    let oldest = match &data.pending {
                        ledgerly_core::Outcome::Value(p) => p.first().map(|d| d.date),
                        ledgerly_core::Outcome::Unsupported(_) => None,
                    };
                    if let Some((from, to)) = oldest.and_then(month_of) {
                        self.form.from = format_entry_date(from);
                        self.form.to = format_entry_date(to);
                    }
                    self.form.date = format_entry_date(self.today);
                    self.form_seeded = true;
                }
                if !self.details_seeded {
                    let year = self.fy().map(|y| y.start.year());
                    self.details = DetailsForm::from_details(&data.details, year);
                    self.details_opened = Some(Box::new(data.details.clone()));
                    self.details_seeded = true;
                }
            }
            TdsFeed::NotEnabled { .. } => {
                if !self.details_seeded {
                    self.details = DetailsForm::default();
                    self.details_opened = None;
                    self.details_seeded = true;
                }
            }
            TdsFeed::Loading | TdsFeed::Failed(_) => {}
        }
    }

    fn tick(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        if let Some(worker) = worker {
            if !self.wanted
                && !self.call.is_pending()
                && let TdsFeed::Ready(data) = &self.feed
                && self.request() != data.request
            {
                self.wanted = true;
            }
            if self.wanted || self.call.is_stale() {
                self.wanted = false;
                let (tax, today, request) = (self.tax, self.today, self.request());
                let quarter = self.quarter;
                self.call.start(worker, move |api| {
                    fetch::fetch(api, tax, today, quarter, request)
                });
            }
        }
        match self.call.poll() {
            Some(Done::Ready(feed)) => {
                self.feed = feed;
                self.seed();
            }
            Some(Done::Lost) => self.feed = TdsFeed::Failed(self.tr.t("tds.lost")),
            None => {}
        }
        let answer = self.action.poll();
        let posted = answer.as_ref().and_then(|_| self.posting.take());
        match answer {
            Some(Done::Ready(Ok(text))) => {
                if let Some(sent) = posted {
                    self.clear_posted(&sent);
                }
                self.typed.saved();
                self.notice = Some((text, false));
                self.role_form = None;
                self.challan_form = None;
                self.wanted = true;
            }
            Some(Done::Ready(Err(refused))) => {
                self.notice = Some((refused.text, true));
                self.role_opened = refused.role.or(self.role_opened);
            }
            Some(Done::Lost) => self.notice = Some((self.tr.t("tds.lost"), true)),
            None => {}
        }
        match self.statement.poll() {
            Some(Done::Ready(Ok(file))) => self.save_statement(&file),
            Some(Done::Ready(Err(text))) => self.notice = Some((text, true)),
            Some(Done::Lost) => self.notice = Some((self.tr.t("tds.lost"), true)),
            None => {}
        }
    }

    /// The return the Return tab shows: Form 27Q (144) rows when N chose them, else the
    /// quarter's return.
    fn shown_ret<'a>(
        &self,
        data: &'a TdsData,
    ) -> &'a Outcome<ledgerly_api::tds::reports::ReturnData> {
        match (&data.abroad_ret, self.abroad()) {
            (Some(r), true) => r,
            (Some(_) | None, _) => &data.ret,
        }
    }

    /// The tax year and quarter (1 to 4) the return tab shows.
    #[must_use]
    pub fn quarter(&self) -> (i32, u8) {
        self.quarter
    }

    /// The quarter before the one on show, from April 2023 (the rules start there).
    fn earlier_quarter(&self) -> Option<(i32, u8)> {
        Some(quarter_before(self.quarter)).filter(|(year, _)| *year >= 2023)
    }

    /// The quarter after the one on show, up to the one the report date is in.
    fn later_quarter(&self) -> Option<(i32, u8)> {
        Some(quarter_after(self.quarter)).filter(|q| *q <= running_quarter(self.today))
    }

    /// Shows the return of `quarter`. A statement form open for the other quarter is closed: its
    /// answers were about that quarter's parties.
    fn show_quarter(&mut self, quarter: Option<(i32, u8)>) {
        if let Some(q) = quarter {
            self.quarter = q;
            self.statement_form = None;
            self.notice = None;
            self.wanted = true;
        }
    }

    /// Whether the Return tab shows the Form 27Q (144) rows.
    #[must_use]
    pub fn abroad(&self) -> bool {
        self.view == ReturnView::Abroad
    }

    /// Asks where to save the engine's statement file and writes it there. Nothing is filed.
    fn save_statement(&mut self, file: &StatementFile) {
        let Some(path) = crate::ui::dialogs::save_file(
            &self.tr.t("tds.stmt.dialog"),
            Some(&file.file_name),
            &[("Text", &["txt"])],
        ) else {
            self.notice = Some((self.tr.t("tds.stmt.cancelled"), true));
            return;
        };
        let shown = crate::ui::shown_path::shown_path(&path);
        self.notice = Some(match std::fs::write(&path, &file.text) {
            Ok(()) => {
                self.statement_form = None;
                let mut said = self.tr.tf("tds.stmt.written", &[("path", &shown)]);
                if !file.left_out.is_empty() {
                    let sums = file.left_out.join(" ");
                    said = format!(
                        "{said} {}",
                        self.tr.tf("tds.stmt.left_out", &[("sums", &sums)])
                    );
                }
                (said, false)
            }
            Err(e) => (
                self.tr.tf(
                    "tds.stmt.failed",
                    &[("path", &shown), ("error", &e.to_string())],
                ),
                true,
            ),
        });
    }

    /// Ctrl+E opens the statement form; a clicked choice answers one of its questions.
    fn apply_statement(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Statement => {
                if self.tab == TdsTab::Return && self.statement_form.is_none() {
                    self.open_statement();
                }
            }
            Cmd::Answer(place, yes) => {
                if let Some(f) = &mut self.statement_form
                    && let Some(q) = f.questions().get(place).copied()
                {
                    f.at = place;
                    f.set(q, yes);
                }
            }
            Cmd::Tab(_)
            | Cmd::Toggle
            | Cmd::Alter
            | Cmd::Save
            | Cmd::SetStatus(_)
            | Cmd::SetOffice(_)
            | Cmd::SetBuyer(_)
            | Cmd::SetBank(_)
            | Cmd::SetSeller(_)
            | Cmd::SetGovernmentChallan(_)
            | Cmd::SetGovernmentCategory(_)
            | Cmd::SetSaleOfGoods(_)
            | Cmd::SetNonFiler(_)
            | Cmd::SetTransporter(_)
            | Cmd::SetNonFiler2023(_)
            | Cmd::SetNonResident(_)
            | Cmd::SetTcsWithin(_)
            | Cmd::SetTcsBand(_)
            | Cmd::SetPermanentEstablishment(_)
            | Cmd::SetAge(_)
            | Cmd::Up(_)
            | Cmd::Down(_)
            | Cmd::Open
            | Cmd::NextList
            | Cmd::Pick(..)
            | Cmd::ShowAll
            | Cmd::Reconcile
            | Cmd::Abroad
            | Cmd::Imported
            | Cmd::Quarter(_)
            | Cmd::Back => {}
        }
    }

    /// Ctrl+E: the statement form for the quarter the return tab shows.
    fn open_statement(&mut self) {
        let TdsFeed::Ready(data) = &self.feed else {
            return;
        };
        let Outcome::Value(r) = self.shown_ret(data) else {
            return;
        };
        let deductees = self.abroad() && r.tax == TaxKind::Tds;
        let mut opted_out: Vec<(LedgerId, String, Option<bool>)> = Vec::new();
        if r.tax == TaxKind::Tcs || deductees {
            for row in &r.deductees {
                if let Some(id) = row.party
                    && !opted_out.iter().any(|c| c.0 == id)
                {
                    opted_out.push((id, row.party_name.clone(), None));
                }
            }
            // The rows with no tax under a declaration or a certificate are in the file too.
            for sum in r.untaxed.iter().filter(|u| u.needed_in_statement()) {
                if let Some(id) = sum.party
                    && !opted_out.iter().any(|c| c.0 == id)
                {
                    opted_out.push((id, sum.party_name.clone(), None));
                }
            }
        }
        // Form 27Q asks each challan's own split; Form 144 does not (its challan field is the
        // total). Nothing is filled in from the rows: the split is what the challan shows.
        let splits = match (deductees, r.regime) {
            (true, Regime::Act1961) => r
                .challans
                .iter()
                .map(|c| SplitInput {
                    payment: c.payment,
                    label: c.challan_number.clone().unwrap_or_else(|| {
                        data.numbers
                            .get(&c.payment)
                            .cloned()
                            .unwrap_or_else(crate::ui::format::no_number)
                    }),
                    date: c.challan_date.unwrap_or(c.date),
                    income_tax: String::new(),
                    surcharge: String::new(),
                    cess: String::new(),
                })
                .collect(),
            (true, Regime::Act2025) | (false, Regime::Act1961 | Regime::Act2025) => Vec::new(),
        };
        self.statement_scroll = Reveal::Pending;
        self.statement_form = Some(StatementQuestions {
            sequence: "1".to_owned(),
            earlier_regular: None,
            previous_token: String::new(),
            address_changed: None,
            responsible_address_changed: None,
            collectees_confirmed: None,
            opted_out,
            splits,
            within_limit: false,
            ask_addresses: r.regime == Regime::Act1961,
            tcs: r.tax == TaxKind::Tcs,
            deductees,
            at: 0,
        });
        self.notice = None;
    }

    /// The button beside what the return finds to correct: stores the working of the quarter's
    /// vouchers saved without one, as an import saves them, where the tax is what they hold, and
    /// names the others (round s111). No line of a voucher changes.
    fn record_unworked(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let (year, quarter) = self.quarter;
        let (Some(worker), Some((from, to))) = (
            worker,
            ledgerly_api::tds::reports::quarter_dates(year, quarter),
        ) else {
            return;
        };
        if self.action.is_pending() {
            return;
        }
        let tr = self.tr.clone();
        self.action.start(worker, move |api| {
            fetch::record_unworked(api, &tr, from, to).map_err(ActionRefused::from)
        });
    }

    /// Ctrl+A on the statement form: the engine writes the file, or says why not.
    fn write_statement(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let Some(worker) = worker else {
            return;
        };
        let Some(f) = &self.statement_form else {
            return;
        };
        if self.statement.is_pending() {
            return;
        }
        let options = match f.options() {
            Ok(o) => o,
            Err(key) => {
                self.refuse(self.tr.t(key));
                return;
            }
        };
        let (tax, (year, quarter), tr) = (self.tax, self.quarter, self.tr.clone());
        let abroad = self.abroad() && tax == TaxKind::Tds;
        self.statement.start(worker, move |api| {
            fetch::statement(api, tax, year, quarter, abroad, &options)
                .map_err(|reason| tr.tf("tds.stmt.refused", &[("reason", &reason)]))
        });
    }

    #[allow(clippy::too_many_lines, reason = "one arm per command of the screen")]
    fn apply(&mut self, cmd: Cmd, worker: Option<&crate::worker::ApiWorker>) -> ScreenAction {
        match cmd {
            Cmd::Back => {
                if self.role_form.take().is_none()
                    && self.challan_form.take().is_none()
                    && self.statement_form.take().is_none()
                {
                    return ScreenAction::Pop;
                }
            }
            Cmd::Tab(tab) => {
                self.tab = tab;
                self.role_form = None;
                self.challan_form = None;
                self.statement_form = None;
            }
            Cmd::Statement | Cmd::Answer(..) => self.apply_statement(cmd),
            Cmd::Imported => self.record_unworked(worker),
            Cmd::Quarter(false) => self.show_quarter(self.earlier_quarter()),
            Cmd::Quarter(true) => self.show_quarter(self.later_quarter()),
            Cmd::Abroad => {
                if self.tab == TdsTab::Return
                    && self.tax == TaxKind::Tds
                    && self.statement_form.is_none()
                {
                    self.view = self.view.other();
                    self.notice = None;
                }
            }
            Cmd::Up(n) => self.step(n, false),
            Cmd::Down(n) => self.step(n, true),
            Cmd::Open => self.open(),
            Cmd::NextList => {
                if let Some(f) = &mut self.statement_form {
                    let len = f.questions().len().max(1);
                    f.at = f.at.saturating_add(1) % len;
                }
                if let Some(f) = &mut self.role_form {
                    f.list = usize::from(f.list == 0 && f.pick.kind != RoleKind::None);
                }
            }
            Cmd::Pick(list, place) => {
                let tax = self.tax;
                if let Some(f) = &mut self.role_form {
                    f.list = list;
                    set_place(tax, &mut f.pick, list, place);
                }
            }
            Cmd::ShowAll => {
                if self.tab == TdsTab::Challans {
                    self.listed = match self.listed {
                        Listed::Pending => Listed::All,
                        Listed::All => Listed::Pending,
                    };
                    self.challan_row = 0;
                }
            }
            Cmd::Reconcile => {
                if self.tab == TdsTab::Challans {
                    self.reconcile(worker);
                }
            }
            Cmd::Alter => self.tab = TdsTab::Details,
            Cmd::Toggle => self.toggle(),
            Cmd::SetStatus(_)
            | Cmd::SetOffice(_)
            | Cmd::SetBuyer(_)
            | Cmd::SetBank(_)
            | Cmd::SetSeller(_)
            | Cmd::SetGovernmentChallan(_)
            | Cmd::SetGovernmentCategory(_)
            | Cmd::SetSaleOfGoods(_)
            | Cmd::SetNonFiler(_)
            | Cmd::SetTransporter(_)
            | Cmd::SetNonFiler2023(_)
            | Cmd::SetNonResident(_)
            | Cmd::SetTcsWithin(_)
            | Cmd::SetTcsBand(_)
            | Cmd::SetPermanentEstablishment(_)
            | Cmd::SetAge(_) => self.set_field(cmd),
            Cmd::Save => match self.tab {
                TdsTab::Payment => self.post(worker),
                TdsTab::Details if self.role_form.is_some() => self.save_role(worker),
                TdsTab::Details => self.save_details(worker),
                TdsTab::Return => self.write_statement(worker),
                TdsTab::Outstandings | TdsTab::Challans => {}
            },
        }
        ScreenAction::Stay
    }

    /// T: shows the other tax, loaded afresh.
    fn toggle(&mut self) {
        self.tax = match self.tax {
            TaxKind::Tds => TaxKind::Tcs,
            TaxKind::Tcs => TaxKind::Tds,
        };
        self.feed = TdsFeed::Loading;
        self.form_seeded = false;
        self.details_seeded = false;
        self.role_form = None;
        self.challan_form = None;
        self.statement_form = None;
        self.view = ReturnView::Residents;
        self.role_row = 0;
        self.challan_row = 0;
        self.notice = None;
        self.wanted = true;
    }

    /// A list choice of the details or role form.
    #[allow(clippy::too_many_lines, reason = "one arm per command of the forms")]
    fn set_field(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::SetStatus(status) => self.details.status = status,
            Cmd::SetOffice(office) => self.details.office = office,
            Cmd::SetBuyer(buyer) => self.details.buyer = buyer,
            Cmd::SetBank(bank) => self.details.bank = bank,
            Cmd::SetSeller(seller) => self.details.seller = seller,
            Cmd::SetGovernmentChallan(challan) => self.details.government_challan = challan,
            Cmd::SetGovernmentCategory(category) => self.details.government.category = category,
            Cmd::SetSaleOfGoods(collection) => {
                if let Some(f) = &mut self.role_form {
                    f.pick.sale_of_goods = collection;
                }
            }
            Cmd::SetTransporter(held) => {
                if let Some(f) = &mut self.role_form {
                    f.pick.transporter = held;
                }
            }
            Cmd::SetNonFiler(answer) => {
                if let Some(f) = &mut self.role_form {
                    f.pick.non_filer = answer;
                }
            }
            Cmd::SetNonFiler2023(answer) => {
                if let Some(f) = &mut self.role_form {
                    f.pick.non_filer_2023_24 = answer;
                }
            }
            Cmd::SetNonResident(answers) => {
                if let Some(f) = &mut self.role_form {
                    f.pick.non_resident = answers;
                }
            }
            Cmd::SetTcsWithin(answer) => {
                if let Some(f) = &mut self.role_form {
                    // Yes leaves no band; No keeps the band already chosen; not answered clears
                    // the year's answer.
                    f.pick.tcs_surcharge = answer.map(|within| TcsSurchargeAnswer {
                        within_surcharge_threshold: within,
                        past_threshold: f
                            .pick
                            .tcs_surcharge
                            .and_then(|a| a.past_threshold)
                            .filter(|_| !within),
                    });
                }
            }
            Cmd::SetTcsBand(band) => {
                if let Some(f) = &mut self.role_form
                    && let Some(a) = f.pick.tcs_surcharge.as_mut()
                    && !a.within_surcharge_threshold
                {
                    a.past_threshold = band;
                }
            }
            Cmd::SetPermanentEstablishment(answer) => {
                if let Some(f) = &mut self.role_form {
                    f.pick.permanent_establishment = answer;
                }
            }
            Cmd::SetAge(age) => {
                if let Some(f) = &mut self.role_form {
                    f.age = age;
                }
            }
            Cmd::Back
            | Cmd::Tab(_)
            | Cmd::Statement
            | Cmd::Answer(..)
            | Cmd::Up(_)
            | Cmd::Down(_)
            | Cmd::Open
            | Cmd::NextList
            | Cmd::Pick(..)
            | Cmd::ShowAll
            | Cmd::Reconcile
            | Cmd::Abroad
            | Cmd::Imported
            | Cmd::Quarter(_)
            | Cmd::Alter
            | Cmd::Toggle
            | Cmd::Save => {}
        }
    }

    /// The payments the Challans tab lists: the pending ones, or all with F8.
    fn listed_payments<'a>(&self, data: &'a TdsData) -> Vec<&'a StatPayment> {
        match &data.payments {
            Outcome::Value(p) => p
                .iter()
                .filter(|p| self.listed == Listed::All || !p.challan.is_complete())
                .collect(),
            Outcome::Unsupported(_) => Vec::new(),
        }
    }

    /// Moves the cursor of the open list, or of the tab's table, `n` places.
    fn step(&mut self, n: usize, down: bool) {
        let move_by = |at: usize, len: usize| -> usize {
            let last = len.saturating_sub(1);
            if down {
                at.saturating_add(n).min(last)
            } else {
                at.saturating_sub(n).min(last)
            }
        };
        if let Some(f) = &mut self.statement_form {
            // The choices are No then Yes: down is Yes, up is No.
            if let Some(q) = f.questions().get(f.at).copied() {
                f.set(q, down);
            }
            return;
        }
        let tax = self.tax;
        if let Some(f) = &mut self.role_form {
            let len = list_len(tax, f.pick.kind, f.list);
            let at = move_by(place_of(f.pick, f.list), len);
            set_place(tax, &mut f.pick, f.list, at);
            return;
        }
        let TdsFeed::Ready(data) = &self.feed else {
            return;
        };
        match self.tab {
            TdsTab::Details => self.role_row = move_by(self.role_row, data.roles.len()),
            TdsTab::Challans if self.challan_form.is_none() => {
                let len = self.listed_payments(data).len();
                self.challan_row = move_by(self.challan_row, len);
            }
            TdsTab::Challans | TdsTab::Outstandings | TdsTab::Payment | TdsTab::Return => {}
        }
    }

    /// Enter: opens the role form, or the challan form, on the cursor's row.
    fn open(&mut self) {
        let TdsFeed::Ready(data) = &self.feed else {
            return;
        };
        match self.tab {
            TdsTab::Details if self.role_form.is_none() => {
                if let Some(row) = data.roles.get(self.role_row) {
                    let (age, born) = match row.pick.age {
                        PayeeAge::NotRecorded => (AgeKind::NotRecorded, String::new()),
                        PayeeAge::BornOn(d) => (AgeKind::BornOn, format_entry_date(d)),
                        PayeeAge::NotAnIndividual => (AgeKind::NotAnIndividual, String::new()),
                    };
                    self.role_opened = Some(row.pick);
                    self.role_form = Some(RoleForm {
                        ledger: row.id,
                        name: row.ledger.clone(),
                        pick: row.pick,
                        list: 0,
                        age,
                        born,
                    });
                    self.notice = None;
                }
            }
            TdsTab::Challans if self.challan_form.is_none() => {
                let listed = self.listed_payments(data);
                if let Some(p) = listed.get(self.challan_row) {
                    let c = &p.challan;
                    let form = ChallanForm {
                        payment: p.payment,
                        label: p
                            .number
                            .clone()
                            .unwrap_or_else(crate::ui::format::no_number),
                        bsr: c.bsr_code.clone().unwrap_or_default(),
                        number: c.challan_number.clone().unwrap_or_default(),
                        date: c.challan_date.map_or_else(String::new, format_entry_date),
                        cheque: c.cheque_number.clone().unwrap_or_default(),
                        cheque_date: c.cheque_date.map_or_else(String::new, format_entry_date),
                        deposit: deposit_form(c.deposit.as_ref(), data),
                        held: c.deposit.clone(),
                        held_challan: (
                            c.bsr_code.clone().unwrap_or_default(),
                            c.challan_number.clone().unwrap_or_default(),
                        ),
                        focus: true,
                    };
                    self.challan_form = Some(form);
                    self.notice = None;
                }
            }
            TdsTab::Details
            | TdsTab::Challans
            | TdsTab::Outstandings
            | TdsTab::Payment
            | TdsTab::Return => {}
        }
    }

    fn save_role(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let Some(worker) = worker else {
            return;
        };
        let Some(f) = self.role_form.clone() else {
            return;
        };
        if self.action.is_pending() {
            return;
        }
        let age = match (self.tax, f.pick.kind, f.age) {
            (TaxKind::Tds, RoleKind::Party, AgeKind::NotRecorded) => Some(PayeeAge::NotRecorded),
            (TaxKind::Tds, RoleKind::Party, AgeKind::NotAnIndividual) => {
                Some(PayeeAge::NotAnIndividual)
            }
            (TaxKind::Tds, RoleKind::Party, AgeKind::BornOn) => {
                // A date of birth is typed in full; a day and month alone would take the
                // financial year's.
                let full = f.born.trim().split(['-', '/']).count() == 3;
                let Some(Ok(born)) = self
                    .fy()
                    .filter(|_| full)
                    .map(|fy| parse_entry_date(&f.born, fy))
                else {
                    self.refuse(self.tr.t("tds.role.bad_born"));
                    return;
                };
                Some(PayeeAge::BornOn(born))
            }
            (TaxKind::Tcs, _, _)
            | (TaxKind::Tds, RoleKind::None | RoleKind::Nature | RoleKind::Duty, _) => None,
        };
        let (tax, saved) = (
            self.tax,
            self.tr.tf(
                "tds.role.saved",
                &[("tax", self.tax.label()), ("ledger", &f.name)],
            ),
        );
        let of = fetch::RoleOf {
            tax,
            ledger: f.ledger,
            year: fetch::year_of(self.today),
        };
        let opened = self.role_opened.unwrap_or(f.pick);
        let partly = self.tr.t("tds.role.partly_saved");
        self.action.save(worker, move |api| {
            fetch::save_role(api, of, &f.name, opened, f.pick, age)
                .map(|()| saved)
                .map_err(|e| ActionRefused {
                    text: match e.kept {
                        Some(_) => partly.replace("{reason}", &e.reason),
                        None => e.reason,
                    },
                    role: e.kept,
                })
        });
    }

    /// What is wrong with the BSR code or challan number typed, named by its field. What the payment
    /// holds already is kept as it is.
    fn challan_problem(&self, f: &ChallanForm) -> Option<String> {
        let (bsr, number) = (f.bsr.trim(), f.number.trim());
        let (held_bsr, held_number) = &f.held_challan;
        [
            ("tds.bsr", bsr != held_bsr, bsr_problem(bsr)),
            (
                "tds.challan_no",
                number != held_number,
                challan_number_problem(number),
            ),
        ]
        .into_iter()
        .find_map(|(what, changed, problem)| {
            let problem = problem.filter(|_| changed)?;
            Some(format!("{}: {problem}", self.tr.t(what)))
        })
    }

    /// Alt+R: checks the challan form's fields and enters them on the payment.
    fn reconcile(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let Some(worker) = worker else {
            return;
        };
        let Some(f) = self.challan_form.clone() else {
            return;
        };
        if self.action.is_pending() {
            return;
        }
        let (bsr, number) = (f.bsr.trim(), f.number.trim());
        if bsr.is_empty() || number.is_empty() || f.date.trim().is_empty() {
            let need = if self.book_entry() {
                "tds.chl.need_book"
            } else {
                "tds.chl.need"
            };
            self.refuse(self.tr.t(need));
            return;
        }
        if let Some(why) = self.challan_problem(&f) {
            self.refuse(why);
            return;
        }
        let Some(challan_date) = self.date(&f.date) else {
            self.refuse(self.tr.t("tds.chl.bad_date"));
            return;
        };
        let (cheque, cheque_on) = (f.cheque.trim(), f.cheque_date.trim());
        let cheque = match (cheque.is_empty(), cheque_on.is_empty()) {
            (true, true) => None,
            (false, false) => {
                if let Some(problem) = challan_field_problem(cheque) {
                    self.refuse(format!("{}: {problem}", self.tr.t("tds.chl.cheque")));
                    return;
                }
                let Some(date) = self.date(cheque_on) else {
                    self.refuse(self.tr.t("tds.chl.bad_date"));
                    return;
                };
                Some(ChequeDetails {
                    number: cheque.to_owned(),
                    date,
                })
            }
            (true, false) | (false, true) => {
                self.refuse(self.tr.t("tds.chl.cheque_partial"));
                return;
            }
        };
        let details = ChallanDetails {
            bsr_code: bsr.to_owned(),
            challan_number: number.to_owned(),
            challan_date,
            cheque,
        };
        let deposit = match &self.feed {
            TdsFeed::Ready(data) => match read_deposit(&f.deposit, data) {
                Ok(d) => d.filter(|_| f.deposit != deposit_form(f.held.as_ref(), data)),
                Err(key) => {
                    self.refuse(self.tr.t(key));
                    return;
                }
            },
            TdsFeed::NotEnabled { .. } | TdsFeed::Loading | TdsFeed::Failed(_) => None,
        };
        let done = self.tr.tf("tds.chl.reconciled", &[("payment", &f.label)]);
        let payment = f.payment;
        self.action.save(worker, move |api| {
            fetch::reconcile(api, payment, &details, deposit.as_ref())
                .map(|()| done)
                .map_err(ActionRefused::from)
        });
    }

    fn refuse(&mut self, text: String) {
        self.notice = Some((text, true));
    }

    /// Posts the stat payment, with the challan when all three of its fields are typed.
    fn post(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let Some(worker) = worker else {
            return;
        };
        if !matches!(self.feed, TdsFeed::Ready(_)) || self.action.is_pending() {
            return;
        }
        let Some(request) = self.request() else {
            self.refuse(self.form_problem());
            return;
        };
        let f = self.form.clone();
        let typed = [&f.bsr, &f.number, &f.challan_date]
            .iter()
            .filter(|s| !s.trim().is_empty())
            .count();
        let challan = match typed {
            0 => None,
            3 => {
                for (what, problem) in [
                    ("tds.bsr", bsr_problem(f.bsr.trim())),
                    ("tds.challan_no", challan_number_problem(f.number.trim())),
                ] {
                    let what = self.tr.t(what);
                    if let Some(problem) = problem {
                        self.refuse(format!("{what}: {problem}"));
                        return;
                    }
                }
                let Some(date) = self.date(&f.challan_date) else {
                    self.refuse(self.tr.t("tds.pay.bad_challan_date"));
                    return;
                };
                Some(fetch::ChallanInput {
                    bsr: f.bsr.trim().to_owned(),
                    number: f.number.trim().to_owned(),
                    date,
                })
            }
            _ => {
                self.refuse(self.tr.t("tds.pay.challan_partial"));
                return;
            }
        };
        let shown = if let TdsFeed::Ready(data) = &self.feed
            && data.request.as_ref() == Some(&request)
        {
            data.draft.clone().and_then(Outcome::value)
        } else {
            None
        };
        let (tax, tr) = (self.tax, self.tr.clone());
        self.action.start_asking(worker, move |api| {
            let paid = fetch::post_payment(api, tax, &request, challan.as_ref(), shown.as_ref());
            paid.map(|(number, paid)| {
                tr.tf(
                    "tds.pay.posted",
                    &[
                        ("number", &number),
                        ("amount", &crate::ui::format::amount(paid)),
                    ],
                )
            })
            .map_err(ActionRefused::from)
        });
        self.posting = Some(f);
    }

    /// Empties the challan of the payment posted from `sent`. What was typed since is of the next
    /// one and stays; a refused payment never comes here, so its challan stays too (round s111).
    fn clear_posted(&mut self, sent: &PaymentForm) {
        let form = &mut self.form;
        for (now, then) in [
            (&mut form.bsr, &sent.bsr),
            (&mut form.number, &sent.number),
            (&mut form.challan_date, &sent.challan_date),
            (&mut form.deposit.interest, &sent.deposit.interest),
            (&mut form.deposit.fee, &sent.deposit.fee),
        ] {
            if now == then {
                now.clear();
            }
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "each answer of the details form checked in the form's order"
    )]
    fn save_details(&mut self, worker: Option<&crate::worker::ApiWorker>) {
        let Some(worker) = worker else {
            return;
        };
        if self.action.is_pending() {
            return;
        }
        let d = &self.details;
        if d.name.trim().is_empty() || d.designation.trim().is_empty() {
            self.refuse(self.tr.t("tds.details.need_person"));
            return;
        }
        let Ok(responsible_state) = typed_state(&d.responsible_state) else {
            self.refuse(self.tr.t("tds.details.bad_state"));
            return;
        };
        let Ok(government_state) = typed_state(&d.government.state) else {
            self.refuse(self.tr.t("tds.details.bad_government_state"));
            return;
        };
        // What the form does not show (the countries) is kept as stored.
        let (mut contact, mut buyer_years, mut seller_years) = match &self.feed {
            TdsFeed::Ready(data) => (
                (*data.details.statement).clone(),
                data.details.buyer_years.clone(),
                data.details.seller_years.clone(),
            ),
            TdsFeed::NotEnabled { .. } | TdsFeed::Loading | TdsFeed::Failed(_) => (
                ledgerly_api::tds::masters::StatementContact::default(),
                std::collections::BTreeMap::new(),
                std::collections::BTreeMap::new(),
            ),
        };
        let trim = |s: &str| s.trim().to_owned();
        contact.branch = trim(&d.branch);
        contact.email = trim(&d.email);
        contact.phone_country = trim(&d.phone_country);
        contact.phone = trim(&d.phone);
        contact.responsible_pan = trim(&d.responsible_pan);
        contact.responsible_address = d
            .responsible_address
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect();
        contact.responsible_state = responsible_state;
        contact.responsible_pin = trim(&d.responsible_pin);
        contact.responsible_email = trim(&d.responsible_email);
        contact.responsible_phone_country = trim(&d.responsible_phone_country);
        contact.responsible_mobile = trim(&d.responsible_mobile);
        // The answer is for the current financial year; other years are kept as stored.
        // TDS asks the buyer answer and TCS the seller answer; the other is kept as stored.
        if let Some(year) = self.fy().map(|y| y.start.year()) {
            let (years, answer) = match self.tax {
                TaxKind::Tds => (&mut buyer_years, d.buyer),
                TaxKind::Tcs => (&mut seller_years, d.seller),
            };
            match answer {
                Some(answer) => years.insert(year, answer),
                None => years.remove(&year),
            };
        }
        let details = DeductorDetails {
            tan: d.tan.trim().to_owned(),
            status: d.status,
            office: d.office,
            responsible_name: d.name.trim().to_owned(),
            responsible_designation: d.designation.trim().to_owned(),
            buyer_years,
            statement: Box::new(contact),
            // TCS does not ask; a bank's answer is kept for TDS only.
            bank: self.tax == TaxKind::Tds && d.bank,
            // Asked only of a Government office.
            government_challan: (d.office == DeductorOffice::Government)
                .then_some(d.government_challan)
                .flatten(),
            // Asked only of a Government office; another keeps none.
            government: if d.office == DeductorOffice::Government {
                let g = &d.government;
                GovernmentDetails {
                    category: g.category,
                    state: government_state,
                    ministry: trim(&g.ministry),
                    ministry_other: trim(&g.ministry_other),
                    pao_code: trim(&g.pao_code),
                    pao_registration: trim(&g.pao_registration),
                    ddo_code: trim(&g.ddo_code),
                    ddo_registration: trim(&g.ddo_registration),
                    ain: trim(&g.ain),
                }
            } else {
                GovernmentDetails::default()
            },

            seller_years,
            income_tax: DeductorIncomeTax {
                tan_registration: trim(&d.tan_registration),
                circle_ward: trim(&d.circle_ward),
                responsible_parent: trim(&d.parent),
            },
        };
        let (tax, saved) = (self.tax, self.tr.t("tds.details.saved"));
        let opened = self.details_opened.clone();
        self.action.save(worker, move |api| {
            fetch::save_details(api, tax, opened.as_deref(), &details)
                .map(|()| saved)
                .map_err(ActionRefused::from)
        });
        self.details_seeded = false;
    }

    fn subtitle_text(&self, tr: &Tr) -> String {
        match &self.feed {
            TdsFeed::Ready(data) => {
                let act = match &data.regime {
                    ledgerly_core::Outcome::Value(r) => r.label().to_owned(),
                    ledgerly_core::Outcome::Unsupported(u) => u.what.clone(),
                };
                tr.tf(
                    "tds.subtitle",
                    &[
                        ("company", &data.company),
                        ("tan", &data.details.tan),
                        ("act", &act),
                    ],
                )
            }
            TdsFeed::NotEnabled { company } => tr.tf(
                "tds.subtitle_off",
                &[("company", company), ("tax", self.tax.label())],
            ),
            TdsFeed::Loading | TdsFeed::Failed(_) => String::new(),
        }
    }
}

/// The natures of the second list for `tax`: the rule pack's words, in the screen's language where
/// it has them.
fn natures(tax: TaxKind) -> Vec<String> {
    let words = crate::i18n::lit;
    match tax {
        TaxKind::Tds => TdsNature::ALL.iter().map(|n| words(n.label())).collect(),
        TaxKind::Tcs => TcsNature::ALL.iter().map(|n| words(n.label())).collect(),
    }
}

/// How many choices list `list` of the role form has for `kind`.
fn list_len(tax: TaxKind, kind: RoleKind, list: usize) -> usize {
    if list == 0 {
        return RoleKind::ALL.len();
    }
    match kind {
        RoleKind::None => 0,
        RoleKind::Party => DeducteeType::ALL.len(),
        RoleKind::Nature => natures(tax).len(),
        RoleKind::Duty => natures(tax).len().saturating_add(1),
    }
}

/// The place of the chosen item in list `list`.
fn place_of(pick: RolePick, list: usize) -> usize {
    if list == 0 {
        return RoleKind::ALL
            .iter()
            .position(|k| *k == pick.kind)
            .unwrap_or(0);
    }
    match pick.kind {
        RoleKind::None => 0,
        RoleKind::Party => DeducteeType::ALL
            .iter()
            .position(|t| *t == pick.party)
            .unwrap_or(0),
        RoleKind::Nature => pick.nature,
        RoleKind::Duty => pick.duty,
    }
}

/// Chooses the item at `place` of list `list`; a place past the list's end is ignored.
fn set_place(tax: TaxKind, pick: &mut RolePick, list: usize, place: usize) {
    if place >= list_len(tax, pick.kind, list) {
        return;
    }
    if list == 0 {
        if let Some(kind) = RoleKind::ALL.get(place) {
            pick.kind = *kind;
        }
        return;
    }
    match pick.kind {
        RoleKind::None => {}
        RoleKind::Party => {
            if let Some(t) = DeducteeType::ALL.get(place) {
                pick.party = *t;
            }
        }
        RoleKind::Nature => pick.nature = place,
        RoleKind::Duty => pick.duty = place,
    }
}

/// Reads the screen's keys. The number keys and T are not read while a text field has the
/// keyboard; Ctrl+A, Ctrl+Enter and Esc are.
fn read_keys(ui: &Ui, tab: TdsTab, list_open: bool) -> Vec<Cmd> {
    use egui::{Key, Modifiers};
    let ctx = ui.ctx();
    let typing = ctx.egui_wants_keyboard_input();
    let mut out = Vec::new();
    ctx.input_mut(|i| {
        if !typing {
            for (tab, key) in
                TdsTab::ALL
                    .into_iter()
                    .zip([Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5])
            {
                if i.consume_key(Modifiers::NONE, key) {
                    out.push(Cmd::Tab(tab));
                }
            }
            if i.consume_key(Modifiers::NONE, Key::T) {
                out.push(Cmd::Toggle);
            }
            let up = i.count_and_consume_key(Modifiers::NONE, Key::ArrowUp);
            let down = i.count_and_consume_key(Modifiers::NONE, Key::ArrowDown);
            // Tab first, so Tab then an arrow in one frame moves in the second list.
            if list_open && i.consume_key(Modifiers::NONE, Key::Tab) {
                out.push(Cmd::NextList);
            }
            if up > 0 {
                out.push(Cmd::Up(up));
            }
            if down > 0 {
                out.push(Cmd::Down(down));
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) {
                out.push(Cmd::Open);
            }
        }
        if tab == TdsTab::Challans {
            if i.consume_key(Modifiers::NONE, Key::F8) {
                out.push(Cmd::ShowAll);
            }
            if i.consume_key(Modifiers::ALT, Key::R) {
                out.push(Cmd::Reconcile);
            }
        }
        if tab == TdsTab::Return && i.consume_key(Modifiers::COMMAND, Key::E) {
            out.push(Cmd::Statement);
        }
        if tab == TdsTab::Return && !typing && !list_open && i.consume_key(Modifiers::NONE, Key::N)
        {
            out.push(Cmd::Abroad);
        }
        if tab == TdsTab::Return && !typing && !list_open {
            if i.consume_key(Modifiers::NONE, Key::PageUp) {
                out.push(Cmd::Quarter(false));
            }
            if i.consume_key(Modifiers::NONE, Key::PageDown) {
                out.push(Cmd::Quarter(true));
            }
        }
        if i.consume_key(Modifiers::COMMAND, Key::Enter) {
            out.push(Cmd::Alter);
        }
        if i.consume_key(Modifiers::COMMAND, Key::A) {
            out.push(Cmd::Save);
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            out.push(Cmd::Back);
        }
    });
    out
}

impl Screen for TdsScreen {
    fn title(&self, tr: &Tr) -> String {
        tr.t("tds.title")
    }

    fn sidebar_title(&self, tr: &Tr) -> String {
        tr.t("sidebar.tds")
    }

    fn subtitle(&self, tr: &Tr) -> Option<String> {
        Some(self.subtitle_text(tr))
    }

    fn key_bar_name(&self, tr: &Tr) -> String {
        let tax = self.tax.label();
        match self.tab {
            TdsTab::Payment => tr.t("tds.tab.payment"),
            TdsTab::Details if self.role_form.is_some() => tr.tf("tds.col.role", &[("tax", tax)]),
            TdsTab::Details => tr.tf("tds.key.details_name", &[("tax", tax)]),
            TdsTab::Challans if self.challan_form.is_some() => tr.t("tds.challan"),
            TdsTab::Challans => tr.t("tds.tab.challans"),
            TdsTab::Return if self.statement_form.is_some() => tr.t("tds.key.statement"),
            TdsTab::Outstandings | TdsTab::Return => tr.t("tds.title"),
        }
    }

    fn keys(&self, tr: &Tr) -> Vec<crate::screen::KeyHint> {
        use crate::screen::KeyHint;
        const TABS: &str = "1 2 3 4 5";
        if matches!(self.feed, TdsFeed::NotEnabled { .. }) && self.tab != TdsTab::Details {
            return vec![
                KeyHint::new("Ctrl+Enter", tr.t("tds.key.record")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ];
        }
        match self.tab {
            TdsTab::Payment => vec![
                KeyHint::new("Tab", tr.t("tds.key.next_field")),
                KeyHint::new("Ctrl+A", tr.t("tds.key.post")),
                KeyHint::new(TABS, tr.t("tds.key.tabs")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            TdsTab::Details if self.role_form.is_some() => vec![
                KeyHint::new("Tab", tr.t("tds.key.next_list")),
                KeyHint::new("\u{2191} \u{2193}", tr.t("tds.key.choose")),
                KeyHint::new("Ctrl+A", tr.t("tds.key.save")),
                KeyHint::new("Esc", tr.t("tds.key.cancel")),
            ],
            TdsTab::Details => vec![
                KeyHint::new("Tab", tr.t("tds.key.next_field")),
                KeyHint::new("Enter", tr.t("tds.key.alter_role")),
                KeyHint::new("Ctrl+A", tr.t("tds.key.save")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            TdsTab::Challans if self.challan_form.is_some() => vec![
                KeyHint::new("Tab", tr.t("tds.key.next_field")),
                KeyHint::new("Alt+R", tr.t("tds.key.reconcile")),
                KeyHint::new("Esc", tr.t("tds.key.cancel")),
            ],
            TdsTab::Challans => vec![
                KeyHint::new("Enter", tr.t("tds.key.enter_challan")),
                KeyHint::new("F8", tr.t("tds.key.show_all")),
                KeyHint::new(TABS, tr.t("tds.key.tabs")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            TdsTab::Return if self.statement_form.is_some() => vec![
                KeyHint::new("Tab", tr.t("tds.key.next_field")),
                KeyHint::new("Ctrl+A", tr.t("tds.key.write")),
                KeyHint::new("Esc", tr.t("tds.key.cancel")),
            ],
            TdsTab::Return if self.abroad() => vec![
                KeyHint::new(TABS, tr.t("tds.key.tabs")),
                KeyHint::new("Ctrl+E", tr.t("tds.key.statement")),
                KeyHint::new("N", tr.t("tds.key.residents")),
                KeyHint::new("PgUp PgDn", tr.t("tds.key.quarter")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            TdsTab::Return if self.tax == TaxKind::Tds => vec![
                KeyHint::new(TABS, tr.t("tds.key.tabs")),
                KeyHint::new("Ctrl+E", tr.t("tds.key.statement")),
                KeyHint::new("N", tr.t("tds.key.non_residents")),
                KeyHint::new("PgUp PgDn", tr.t("tds.key.quarter")),
                KeyHint::new("T", tr.t("tds.key.toggle")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            TdsTab::Return => vec![
                KeyHint::new(TABS, tr.t("tds.key.tabs")),
                KeyHint::new("Ctrl+E", tr.t("tds.key.statement")),
                KeyHint::new("PgUp PgDn", tr.t("tds.key.quarter")),
                KeyHint::new("T", tr.t("tds.key.toggle")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
            TdsTab::Outstandings => vec![
                KeyHint::new(TABS, tr.t("tds.key.tabs")),
                KeyHint::new("T", tr.t("tds.key.toggle")),
                KeyHint::new("Ctrl+Enter", tr.t("tds.alter")),
                KeyHint::new("Esc", tr.t("chrome.back")),
            ],
        }
    }

    fn cursor_label(&self, _ctx: &AppCtx) -> Option<String> {
        Some(self.key_bar_name(&self.tr))
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut AppCtx) -> ScreenAction {
        self.tr = ctx.tr.clone();
        let worker = ctx.api.as_ref();
        let mut action = ScreenAction::Stay;
        let list_open = self.role_form.is_some() || self.statement_form.is_some();
        // The payment and the company's details are typed in their tab; the other tabs open a form.
        let form = list_open
            || self.challan_form.is_some()
            || matches!(self.tab, TdsTab::Payment | TdsTab::Details);
        self.typed.guard(ui, form);
        for cmd in read_keys(ui, self.tab, list_open) {
            if matches!(self.apply(cmd, worker), ScreenAction::Pop) {
                action = ScreenAction::Pop;
            }
        }
        self.tick(worker);
        for cmd in self.draw(ui) {
            if matches!(self.apply(cmd, worker), ScreenAction::Pop) {
                action = ScreenAction::Pop;
            }
        }
        if self.busy() {
            crate::ui::skeleton::poll_repaint(ui.ctx());
        }
        action
    }
}

/// Whether `details` are those of a Government office that deposits by book entry, without an
/// income-tax challan (round s62).
fn is_book_entry(details: &DeductorDetails) -> bool {
    details.office == DeductorOffice::Government && details.government_challan == Some(false)
}
