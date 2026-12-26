//! `ledgerly tds ...`: TDS and TCS masters, the working stored on a voucher, statutory payments
//! with their challans, outstandings and the quarterly return data (round s25).
//!
//! Every figure comes from the API; this module only formats it. Output is tab-separated text
//! with amounts in rupees. `tds statement` writes the quarterly statement file the validation
//! utility reads.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_api::security::{Action, ReportFacility};
use ledgerly_api::tds::TaxKind;
use ledgerly_api::tds::deposit::DepositDetails;
use ledgerly_api::tds::masters::{
    DeductorDetails, DeductorIncomeTax, GoodsCertificate, GovernmentDetails, NatureCertificate,
    ReceiptCollection, StatementContact, TcsLedgerRole, TcsSurchargeAnswer, TdsLedgerRole,
};
use ledgerly_api::tds::payment::{ChallanDetails, ChequeDetails, stored_challan};
use ledgerly_api::tds::reports::{Outstandings, ReturnData};
use ledgerly_api::tds::rules::statement::GovernmentCategory;
use ledgerly_api::tds::rules::{
    DeducteeType, DeductionStatus, DeductorOffice, DeductorStatus, LowerCertificate,
    NonResidentAnswers, NonResidentIncome, PayeeAge, RateBasis, SurchargeBand, TcsNature,
    TcsStatus, TdsNature,
};
use ledgerly_api::tds::statement::{ChallanSplit, StatementOptions};
use ledgerly_api::tds::voucher::{shown_name, stored_tcs_working, stored_tds_workings};
use ledgerly_api::{Api, Books, Command};
use ledgerly_core::{
    Clock, Date, Decimal, FinancialYear, LedgerId, Outcome, Paise, Rate, StateCode, VoucherId,
};

use crate::{EXIT_COULD_NOT_RUN, open_company, open_company_for_changes, parse_date};

/// The `tds` subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum TdsCmd {
    /// Show the company's deductor (TDS) or collector (TCS) details, or set them with the flags.
    Deductor(Box<DeductorArgs>),
    /// Set or clear the TDS or TCS role of one ledger.
    Ledger(LedgerArgs),
    /// List the ledgers with a TDS or TCS role.
    Ledgers(TaxArgs),
    /// Print the TDS or TCS working stored on a posted voucher.
    Working(WorkingArgs),
    /// Post the statutory payment of what is pending for deductions in a period.
    Pay(PayArgs),
    /// Fill the challan details of a posted statutory payment.
    Challan(ChallanArgs),
    /// List the stat payments whose challan details are not filled (all of them with `--all`).
    Challans(ChallansArgs),
    /// Tax deducted or collected and not yet paid, as on a date.
    Outstandings(OutstandingsArgs),
    /// The deductee and challan rows of one quarter's statement (the data; see `statement`).
    Return(ReturnArgs),
    /// Write one quarter's statement file for the validation utility.
    Statement(StatementArgs),
    /// Work out the tax on vouchers saved without a working (imported ones) and store it where it
    /// is what they hold; list the others. No line of a voucher changes.
    Imported(ImportedArgs),
}

/// Arguments of `tds imported`.
#[derive(Debug, Args)]
pub(crate) struct ImportedArgs {
    /// The company file.
    file: PathBuf,
    /// First day, YYYY-MM-DD.
    #[arg(long)]
    from: String,
    /// Last day, YYYY-MM-DD.
    #[arg(long)]
    to: String,
}

/// A yes or no the statement file asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum YesNo {
    /// Yes.
    Yes,
    /// No.
    No,
}

impl YesNo {
    pub(crate) fn yes(self) -> bool {
        match self {
            YesNo::Yes => true,
            YesNo::No => false,
        }
    }
}

/// TDS or TCS.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum TaxFlag {
    /// Tax deducted at source.
    Tds,
    /// Tax collected at source.
    Tcs,
}

impl TaxFlag {
    fn kind(self) -> TaxKind {
        match self {
            TaxFlag::Tds => TaxKind::Tds,
            TaxFlag::Tcs => TaxKind::Tcs,
        }
    }
}

/// The deductor's office.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum OfficeFlag {
    /// An office of the Government.
    Government,
    /// Anyone else.
    Other,
}

/// A ledger's role.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum RoleFlag {
    /// A party tax is deducted from (TDS).
    Deductee,
    /// An expense ledger with a nature of payment (TDS).
    Expense,
    /// A buyer tax is collected from (TCS).
    Buyer,
    /// A sales ledger of goods tax is collected on (TCS).
    Goods,
    /// A duty ledger the tax is credited to.
    Duty,
    /// No role: clear it.
    None,
}

/// Arguments naming the company file and the tax.
#[derive(Debug, Args)]
pub(crate) struct TaxArgs {
    /// The company file.
    file: PathBuf,
    /// TDS or TCS.
    #[arg(long, value_enum)]
    tax: TaxFlag,
}

/// Arguments of `tds deductor`.
#[derive(Debug, Args)]
pub(crate) struct DeductorArgs {
    /// The company file.
    file: PathBuf,
    /// TDS or TCS.
    #[arg(long, value_enum)]
    tax: TaxFlag,
    /// Tax deduction and collection account number.
    #[arg(long)]
    tan: Option<String>,
    /// Deductor status: `not_individual_huf`, `individual_huf_above_limit` or
    /// `individual_huf_within_limit`.
    #[arg(long)]
    status: Option<String>,
    /// Government office or other.
    #[arg(long, value_enum)]
    office: Option<OfficeFlag>,
    /// Name of the person responsible.
    #[arg(long)]
    name: Option<String>,
    /// Designation of the person responsible.
    #[arg(long)]
    designation: Option<String>,
    /// Turn the tax off for the company (clears the details).
    #[arg(long)]
    off: bool,
    /// The financial year, by its first calendar year (2025 for 2025-26), that `--buyer`
    /// answers for (TDS only).
    #[arg(long, requires = "buyer")]
    buyer_year: Option<i32>,
    /// Whether the company is a buyer for that year: its turnover exceeded ten crore rupees in
    /// the year before (s.194Q purchase of goods).
    #[arg(long, value_enum, requires = "buyer_year")]
    buyer: Option<YesNo>,
    /// Whether the company is a banking company, co-operative bank or post office, which has
    /// its own limits for TDS on interest (TDS only).
    #[arg(long, value_enum)]
    bank: Option<YesNo>,
    /// A Government office: whether it deposits the tax with an income-tax challan (`yes`) or
    /// without one, by book entry (`no`); due the same day without one, or seven days after the
    /// month with one (r.30(1), r.37CA(1), r.218(1)).
    #[arg(long, value_enum)]
    government_challan: Option<YesNo>,
    /// The financial year, by its first calendar year (2024 for 2024-25), that `--seller`
    /// answers for (TCS only).
    #[arg(long, requires = "seller")]
    seller_year: Option<i32>,
    /// Whether the company is a seller for TCS on the sale of goods that year: its turnover
    /// exceeded ten crore rupees in the year before (s.206C(1H), until 31 March 2025).
    #[arg(long, value_enum, requires = "seller_year")]
    seller: Option<YesNo>,
    #[command(flatten)]
    contact: ContactArgs,
    #[command(flatten)]
    income_tax: IncomeTaxArgs,
    #[command(flatten)]
    government: GovernmentArgs,
}

/// A Government office's category (Annexure 4 of the statement file formats).
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum GovernmentCategoryFlag {
    /// Central Government (A).
    Central,
    /// State Government (S).
    State,
    /// Statutory body of the Central Government (D).
    StatutoryCentral,
    /// Statutory body of a State Government (E).
    StatutoryState,
    /// Autonomous body of the Central Government (G).
    AutonomousCentral,
    /// Autonomous body of a State Government (H).
    AutonomousState,
    /// Local authority of the Central Government (L).
    LocalCentral,
    /// Local authority of a State Government (N).
    LocalState,
}

impl GovernmentCategoryFlag {
    const fn category(self) -> GovernmentCategory {
        match self {
            GovernmentCategoryFlag::Central => GovernmentCategory::Central,
            GovernmentCategoryFlag::State => GovernmentCategory::State,
            GovernmentCategoryFlag::StatutoryCentral => GovernmentCategory::StatutoryCentral,
            GovernmentCategoryFlag::StatutoryState => GovernmentCategory::StatutoryState,
            GovernmentCategoryFlag::AutonomousCentral => GovernmentCategory::AutonomousCentral,
            GovernmentCategoryFlag::AutonomousState => GovernmentCategory::AutonomousState,
            GovernmentCategoryFlag::LocalCentral => GovernmentCategory::LocalCentral,
            GovernmentCategoryFlag::LocalState => GovernmentCategory::LocalState,
        }
    }
}

/// What the statement file of a Government office adds (round s62); each given flag replaces
/// what is stored.
#[derive(Debug, Args)]
pub(crate) struct GovernmentArgs {
    /// The office's category, for the statement file.
    #[arg(long, value_enum)]
    government_category: Option<GovernmentCategoryFlag>,
    /// The State of a State Government office, statutory body, autonomous body or local
    /// authority, by its two-digit GST state code.
    #[arg(long)]
    government_state: Option<u8>,
    /// The ministry code of the file formats' Annexure 3, such as 46 for Railways.
    #[arg(long)]
    ministry: Option<String>,
    /// The ministry's name, for code 99 (Others).
    #[arg(long)]
    ministry_other: Option<String>,
    /// PAO code.
    #[arg(long)]
    pao_code: Option<String>,
    /// PAO registration number.
    #[arg(long)]
    pao_registration: Option<String>,
    /// DDO code.
    #[arg(long)]
    ddo_code: Option<String>,
    /// DDO registration number.
    #[arg(long)]
    ddo_registration: Option<String>,
    /// Accounts Office Identification Number of the PAO, TO or CDDO.
    #[arg(long)]
    ain: Option<String>,
}

impl GovernmentArgs {
    fn any(&self) -> bool {
        self.government_category.is_some()
            || self.government_state.is_some()
            || [
                &self.ministry,
                &self.ministry_other,
                &self.pao_code,
                &self.pao_registration,
                &self.ddo_code,
                &self.ddo_registration,
                &self.ain,
            ]
            .iter()
            .any(|v| v.is_some())
    }

    /// `g` with the given flags applied; refused when the State is not a GST state code.
    fn apply(&self, g: &mut GovernmentDetails) -> Result<(), ExitCode> {
        if let Some(c) = self.government_category {
            g.category = Some(c.category());
        }
        if let Some(code) = self.government_state {
            let Ok(state) = StateCode::new(code) else {
                return Err(refuse("Government state", "not a GST state code"));
            };
            g.state = Some(state);
        }
        for (slot, v) in [
            (&mut g.ministry, &self.ministry),
            (&mut g.ministry_other, &self.ministry_other),
            (&mut g.pao_code, &self.pao_code),
            (&mut g.pao_registration, &self.pao_registration),
            (&mut g.ddo_code, &self.ddo_code),
            (&mut g.ddo_registration, &self.ddo_registration),
            (&mut g.ain, &self.ain),
        ] {
            if let Some(v) = v {
                v.trim().clone_into(slot);
            }
        }
        Ok(())
    }
}

/// The deductor's other income tax details; each given flag replaces what is stored.
#[derive(Debug, Args)]
pub(crate) struct IncomeTaxArgs {
    /// TAN registration number.
    #[arg(long)]
    tan_registration: Option<String>,
    /// Income tax circle/ward.
    #[arg(long)]
    circle_ward: Option<String>,
    /// The person responsible's "son/daughter of".
    #[arg(long)]
    responsible_parent: Option<String>,
}

impl IncomeTaxArgs {
    fn any(&self) -> bool {
        self.tan_registration.is_some()
            || self.circle_ward.is_some()
            || self.responsible_parent.is_some()
    }

    /// `it` with the given flags applied.
    fn apply(&self, it: &mut DeductorIncomeTax) {
        for (slot, v) in [
            (&mut it.tan_registration, &self.tan_registration),
            (&mut it.circle_ward, &self.circle_ward),
            (&mut it.responsible_parent, &self.responsible_parent),
        ] {
            if let Some(v) = v {
                v.trim().clone_into(slot);
            }
        }
    }
}

/// The yes/no answers of `tds deductor`, checked against the tax they belong to.
struct DeductorAnswers<'a> {
    income_tax: &'a IncomeTaxArgs,
    government: &'a GovernmentArgs,
    bank: Option<bool>,
    government_challan: Option<bool>,
    buyer: Option<(i32, bool)>,
    seller: Option<(i32, bool)>,
}

impl DeductorAnswers<'_> {
    fn any(&self) -> bool {
        self.income_tax.any()
            || self.government.any()
            || self.bank.is_some()
            || self.government_challan.is_some()
            || self.buyer.is_some()
            || self.seller.is_some()
    }

    fn apply(&self, details: &mut DeductorDetails) -> Result<(), ExitCode> {
        self.government.apply(&mut details.government)?;
        self.income_tax.apply(&mut details.income_tax);
        if let Some((year, answer)) = self.buyer {
            details.buyer_years.insert(year, answer);
        }
        if let Some((year, answer)) = self.seller {
            details.seller_years.insert(year, answer);
        }
        if let Some(bank) = self.bank {
            details.bank = bank;
        }
        if let Some(challan) = self.government_challan {
            details.government_challan = Some(challan);
        }
        Ok(())
    }
}

/// The answers given to `tds deductor`, or the refusal when one is for the other tax or names
/// a year the calendar cannot hold.
fn deductor_answers(a: &DeductorArgs, kind: TaxKind) -> Result<DeductorAnswers<'_>, ExitCode> {
    if a.bank.is_some() && kind == TaxKind::Tcs {
        return Err(refuse(
            "Bank",
            "the bank answer is for TDS (interest); give --tax tds",
        ));
    }
    if a.buyer_year.is_some() && kind == TaxKind::Tcs {
        return Err(refuse(
            "Buyer year",
            "the buyer answer is for TDS (purchase of goods); give --tax tds",
        ));
    }
    if a.seller_year.is_some() && kind == TaxKind::Tds {
        return Err(refuse(
            "Seller year",
            "the seller answer is for TCS (sale of goods); give --tax tcs",
        ));
    }
    let buyer = a.buyer_year.zip(a.buyer.map(YesNo::yes));
    let seller = a.seller_year.zip(a.seller.map(YesNo::yes));
    for (what, year) in [("Buyer year", buyer), ("Seller year", seller)] {
        if let Some((year, _)) = year
            && FinancialYear::april(year).is_err()
        {
            return Err(refuse(what, "not a year the calendar can hold"));
        }
    }
    Ok(DeductorAnswers {
        income_tax: &a.income_tax,
        government: &a.government,
        bank: a.bank.map(YesNo::yes),
        government_challan: a.government_challan.map(YesNo::yes),
        buyer,
        seller,
    })
}

/// A Government office's statement fields, one per line, each "not given" while empty.
fn print_government(g: &GovernmentDetails) {
    let category = g.category.map_or("not answered", |c| match c {
        GovernmentCategory::Central => "Central Government",
        GovernmentCategory::State => "State Government",
        GovernmentCategory::StatutoryCentral => "statutory body (Central Govt.)",
        GovernmentCategory::StatutoryState => "statutory body (State Govt.)",
        GovernmentCategory::AutonomousCentral => "autonomous body (Central Govt.)",
        GovernmentCategory::AutonomousState => "autonomous body (State Govt.)",
        GovernmentCategory::LocalCentral => "local authority (Central Govt.)",
        GovernmentCategory::LocalState => "local authority (State Govt.)",
    });
    println!("government category\t{category}");
    let state = g
        .state
        .map_or_else(|| "not given".to_owned(), |s| s.name().to_owned());
    println!("government state\t{state}");
    for (label, v) in [
        ("ministry code", &g.ministry),
        ("ministry name (others)", &g.ministry_other),
        ("PAO code", &g.pao_code),
        ("PAO registration number", &g.pao_registration),
        ("DDO code", &g.ddo_code),
        ("DDO registration number", &g.ddo_registration),
        ("AIN", &g.ain),
    ] {
        let v = if v.is_empty() {
            "not given"
        } else {
            v.as_str()
        };
        println!("{label}\t{v}");
    }
}

/// The statement contact details; each given flag replaces what is stored.
#[derive(Debug, Args)]
pub(crate) struct ContactArgs {
    /// Branch or division (Forms 26Q and 27EQ).
    #[arg(long)]
    branch: Option<String>,
    /// The deductor's e-mail.
    #[arg(long)]
    email: Option<String>,
    /// The deductor's country calling code, such as 91 (Forms 140 and 143).
    #[arg(long)]
    phone_country: Option<String>,
    /// The deductor's contact number (Forms 140 and 143).
    #[arg(long)]
    phone: Option<String>,
    /// The responsible person's PAN.
    #[arg(long)]
    responsible_pan: Option<String>,
    /// A line of the responsible person's address (repeat for up to five lines).
    #[arg(long)]
    responsible_address: Vec<String>,
    /// The responsible person's state, by its GST state code (27 for Maharashtra).
    #[arg(long)]
    responsible_state: Option<u8>,
    /// The responsible person's PIN code.
    #[arg(long)]
    responsible_pin: Option<String>,
    /// The responsible person's e-mail.
    #[arg(long)]
    responsible_email: Option<String>,
    /// The responsible person's country (empty is India; Forms 140 and 143).
    #[arg(long)]
    responsible_country: Option<String>,
    /// The responsible person's country calling code (Forms 140 and 143).
    #[arg(long)]
    responsible_phone_country: Option<String>,
    /// The responsible person's mobile number.
    #[arg(long)]
    responsible_mobile: Option<String>,
}

impl ContactArgs {
    fn any(&self) -> bool {
        self.branch.is_some()
            || self.email.is_some()
            || self.phone_country.is_some()
            || self.phone.is_some()
            || self.responsible_pan.is_some()
            || !self.responsible_address.is_empty()
            || self.responsible_state.is_some()
            || self.responsible_pin.is_some()
            || self.responsible_email.is_some()
            || self.responsible_country.is_some()
            || self.responsible_phone_country.is_some()
            || self.responsible_mobile.is_some()
    }

    /// `c` with the given flags applied; a state code not in the table is refused.
    fn apply(&self, c: &mut StatementContact) -> Result<(), ExitCode> {
        let set = |slot: &mut String, v: &Option<String>| {
            if let Some(v) = v {
                v.trim().clone_into(slot);
            }
        };
        set(&mut c.branch, &self.branch);
        set(&mut c.email, &self.email);
        set(&mut c.phone_country, &self.phone_country);
        set(&mut c.phone, &self.phone);
        set(&mut c.responsible_pan, &self.responsible_pan);
        set(&mut c.responsible_pin, &self.responsible_pin);
        set(&mut c.responsible_email, &self.responsible_email);
        set(&mut c.responsible_country, &self.responsible_country);
        set(
            &mut c.responsible_phone_country,
            &self.responsible_phone_country,
        );
        set(&mut c.responsible_mobile, &self.responsible_mobile);
        if !self.responsible_address.is_empty() {
            c.responsible_address.clone_from(&self.responsible_address);
        }
        if let Some(code) = self.responsible_state {
            match StateCode::new(code) {
                Ok(s) => c.responsible_state = Some(s),
                Err(_) => return Err(refuse("Responsible person's state", "not a GST state code")),
            }
        }
        Ok(())
    }
}

/// Arguments of `tds statement`.
#[derive(Debug, Args)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a separate yes/no the form or the command takes"
)]
pub(crate) struct StatementArgs {
    /// The company file.
    file: PathBuf,
    /// TDS or TCS.
    #[arg(long, value_enum)]
    tax: TaxFlag,
    /// The financial or tax year, by the year it starts in (2025 for 2025-26).
    #[arg(long)]
    year: i32,
    /// The quarter, 1 to 4.
    #[arg(long)]
    quarter: u8,
    /// Where to write the file.
    #[arg(long)]
    out: PathBuf,
    /// The day the file is made (YYYY-MM-DD; today when not given).
    #[arg(long)]
    date: Option<String>,
    /// File sequence number.
    #[arg(long, default_value_t = 1)]
    sequence: u32,
    /// Whether a regular statement of this form was filed for an earlier period.
    #[arg(long, value_enum)]
    earlier_regular: YesNo,
    /// The token number of that previous regular statement.
    #[arg(long)]
    previous_token: Option<String>,
    /// Whether the deductor's address changed since the last return (Forms 26Q and 27EQ).
    #[arg(long, value_enum)]
    address_changed: YesNo,
    /// Whether the responsible person's address changed since the last return.
    #[arg(long, value_enum)]
    responsible_address_changed: YesNo,
    /// TCS: no collectee, unless named with --opted-out, opted out of the new tax regime.
    #[arg(long)]
    collectees_confirmed: bool,
    /// A collectee (TCS) or non-resident deductee (`--non-resident`) ledger that opted out of
    /// the new tax regime (repeat for each).
    #[arg(long)]
    opted_out: Vec<String>,
    /// TDS (Forms 26Q and 140): also give the sums within the limit, on which no tax was
    /// deducted (remark Y).
    #[arg(long)]
    within_limit: bool,
    /// TDS: the Form 27Q (Form 144) file of sums to non-residents, not Form 26Q (Form 140).
    #[arg(long)]
    non_resident: bool,
    /// With `--non-resident`: no deductee, unless named with --opted-out, opted out of the new
    /// tax regime.
    #[arg(long)]
    deductees_confirmed: bool,
    /// With `--non-resident` under the 1961 Act, or for a TCS statement with a buyer outside
    /// India (Form 27EQ): a challan's income-tax, surcharge and cess in
    /// whole rupees as the challan shows them, as `PAYMENT=TAX,SURCHARGE,CESS` with the payment
    /// voucher's id (repeat for each challan).
    #[arg(long)]
    challan_split: Vec<String>,
}

/// Arguments of `tds ledger`.
#[derive(Debug, Args)]
pub(crate) struct LedgerArgs {
    /// The company file.
    file: PathBuf,
    /// TDS or TCS.
    #[arg(long, value_enum)]
    tax: TaxFlag,
    /// The ledger's name.
    #[arg(long)]
    ledger: String,
    /// The role.
    #[arg(long, value_enum)]
    role: RoleFlag,
    /// Deductee or buyer type: `individual_huf`, `company`, `firm` or `other`.
    #[arg(long)]
    deductee_type: Option<String>,
    /// Nature of payment (TDS) or of goods (TCS), by code (for example `contractor`, `scrap`).
    #[arg(long)]
    nature: Option<String>,
    /// The buyer gave a declaration that the goods are for manufacturing (TCS).
    #[arg(long)]
    manufacturing_declaration: bool,
    /// Lower-deduction certificate number, for the nature given with `--nature`. It takes the
    /// place of one with the same number or with days in common; others are kept.
    #[arg(long)]
    certificate: Option<String>,
    /// The certificate's rate in per cent.
    #[arg(long)]
    certificate_rate: Option<String>,
    /// First day the certificate is valid (YYYY-MM-DD).
    #[arg(long)]
    certificate_from: Option<String>,
    /// Last day the certificate is valid (YYYY-MM-DD).
    #[arg(long)]
    certificate_to: Option<String>,
    /// A deductee's age, for the senior-citizen limit on interest paid by a bank: a date of
    /// birth (YYYY-MM-DD), `not_individual` or `not_recorded`. Kept as stored when not given.
    #[arg(long)]
    age: Option<String>,
    /// Whether a TCS buyer's receipts collect TCS on the sale of goods (s.206C(1H), to
    /// 31-3-2025). Kept as stored when not given.
    #[arg(long, value_enum)]
    sale_of_goods: Option<SaleOfGoodsFlag>,
    /// The financial year, by its first calendar year (2024 for 2024-25), that `--non-filer`
    /// answers for (a TCS buyer or a TDS deductee).
    #[arg(long, requires = "non_filer")]
    non_filer_year: Option<i32>,
    /// Whether the party is a specified person that year: it has not filed the preceding year's
    /// return within the time and its TDS and TCS were Rs 50,000 or more (s.206AB(3) for a
    /// deductee, s.206CCA(3) for a buyer, until 31 March 2025). Its tax is then at the s.206AB
    /// or s.206CCA rate.
    #[arg(long, value_enum, requires = "non_filer_year")]
    non_filer: Option<YesNo>,
    /// The financial year, by its first calendar year (2026 for 2026-27), that `--transporter`
    /// answers for.
    #[arg(long, requires = "transporter")]
    transporter_year: Option<i32>,
    /// For a deductee paid as a contractor: whether you hold its declaration, with its PAN, that
    /// it carries goods for hire and owns ten goods carriages or fewer at any time that year
    /// (1961 s.194C(6); 2025 s.393(4) Table Sl. 8). Nothing is then deducted from its contract
    /// payments, so keep other work it does for you under another party ledger.
    #[arg(long, value_enum, requires = "transporter_year")]
    transporter: Option<YesNo>,
    /// For a TCS buyer whose address is outside India: whether it has a permanent establishment
    /// in India (Form 27EQ field 32, Form 143 field 13). Kept as stored when not given.
    #[arg(long, value_enum)]
    permanent_establishment: Option<YesNo>,
    /// For a TCS buyer whose address is outside India: the financial year, by its first calendar
    /// year (2024 for 2024-25), that `--within-surcharge-threshold` and `--surcharge-band`
    /// answer for (the surcharge on TCS turns on the year's amounts collected or likely to be).
    #[arg(long)]
    surcharge_year: Option<i32>,
    /// For a deductee whose address is outside India (s.195; 2025 s.393(2) Sl. 17): the kind of
    /// income its sums are. Kept as stored when not given.
    #[arg(long, value_enum)]
    non_resident_income: Option<NonResidentIncomeFlag>,
    /// For a deductee outside India: whether it claims a tax treaty rate (treaty rates are not
    /// worked out, so `yes` refuses its vouchers). Kept as stored when not given.
    #[arg(long, value_enum)]
    treaty_claimed: Option<YesNo>,
    /// For a deductee outside India: whether the year's sums paid or likely to be paid to it stay
    /// within the first surcharge threshold (Rs 50 lakh; Rs 1 crore for a firm or company).
    /// Kept as stored when not given.
    #[arg(long, value_enum)]
    within_surcharge_threshold: Option<YesNo>,
    /// For a deductee outside India whose year's sums are not within the first threshold: the
    /// band they fall in, which gives the surcharge rate (Part II of the Finance Act of the
    /// year). Kept as stored when not given.
    #[arg(long, value_enum)]
    surcharge_band: Option<SurchargeBandFlag>,
}

/// The band of a non-resident's year's sums past the first surcharge threshold.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum SurchargeBandFlag {
    /// Over Rs 50 lakh, up to Rs 1 crore.
    #[value(name = "50l-1cr")]
    Past50Lakh,
    /// Over Rs 1 crore, up to Rs 2 crore.
    #[value(name = "1cr-2cr")]
    Past1Crore,
    /// Over Rs 2 crore, up to Rs 10 crore.
    #[value(name = "2cr-10cr")]
    Past2Crore,
    /// Over Rs 10 crore.
    #[value(name = "over-10cr")]
    Past10Crore,
}

impl SurchargeBandFlag {
    /// The engine's band.
    const fn band(self) -> SurchargeBand {
        match self {
            Self::Past50Lakh => SurchargeBand::Over50LakhTo1Crore,
            Self::Past1Crore => SurchargeBand::Over1CroreTo2Crore,
            Self::Past2Crore => SurchargeBand::Over2CroreTo10Crore,
            Self::Past10Crore => SurchargeBand::Over10Crore,
        }
    }
}

/// The band as `tds ledgers` prints it and `--surcharge-band` takes it.
const fn band_code(band: SurchargeBand) -> &'static str {
    match band {
        SurchargeBand::Over50LakhTo1Crore => "50l-1cr",
        SurchargeBand::Over1CroreTo2Crore => "1cr-2cr",
        SurchargeBand::Over2CroreTo10Crore => "2cr-10cr",
        SurchargeBand::Over10Crore => "over-10cr",
    }
}

/// The kind of income a sum to a non-resident is.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum NonResidentIncomeFlag {
    /// None of interest, royalty, fees for technical services, dividend, capital gains,
    /// winnings or investment income.
    OtherIncome,
    /// Interest by Government or an Indian concern on money borrowed in foreign currency (20%).
    ForeignCurrencyInterest,
    /// Royalty: a book or software, or an approved agreement made after 31 March 1976 (20%).
    Royalty,
    /// Royalty under an agreement of before 1 April 1976 (a foreign company, 50%).
    RoyaltyBefore1976,
    /// Fees for technical services, approved agreement made after 31 March 1976 (20%).
    TechnicalServices,
    /// Fees for technical services under an agreement of before 1 April 1976 (a foreign
    /// company, 50%).
    TechnicalServicesBefore1976,
    /// Dividend under the proviso to s.115A(1)(a)(A) (2025 Act s.207(1) Table Sl. 2) (10%).
    DividendProviso,
    /// Any other dividend (20%).
    OtherDividend,
    /// Investment income of a non-resident Indian: income from a foreign exchange asset of an
    /// individual citizen of India or person of Indian origin (20%).
    InvestmentIncome,
}

/// A buyer's receipts and TCS on the sale of goods.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum SaleOfGoodsFlag {
    /// The receipts collect nothing on the sale of goods.
    NotApplicable,
    /// The receipts collect TCS above the year's limit.
    Collect,
    /// The buyer deducts TDS on its purchases; nothing is collected.
    BuyerDeductsTds,
}

impl SaleOfGoodsFlag {
    fn collection(self) -> ReceiptCollection {
        match self {
            Self::NotApplicable => ReceiptCollection::NotApplicable,
            Self::Collect => ReceiptCollection::Collect,
            Self::BuyerDeductsTds => ReceiptCollection::BuyerDeductsTds,
        }
    }
}

/// Arguments of `tds working`.
#[derive(Debug, Args)]
pub(crate) struct WorkingArgs {
    /// The company file.
    file: PathBuf,
    /// TDS or TCS.
    #[arg(long, value_enum)]
    tax: TaxFlag,
    /// The voucher's id.
    #[arg(long)]
    voucher: u64,
}

/// Arguments of `tds pay`.
#[derive(Debug, Args)]
pub(crate) struct PayArgs {
    /// The company file.
    file: PathBuf,
    /// TDS or TCS.
    #[arg(long, value_enum)]
    tax: TaxFlag,
    /// First day of the deductions paid (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day of the deductions paid (YYYY-MM-DD).
    #[arg(long)]
    to: String,
    /// The bank or cash ledger paid from, by name.
    #[arg(long)]
    bank: String,
    /// The transaction type, number and date of a payment from a bank ledger.
    #[command(flatten)]
    instrument: crate::paid_from::InstrumentArgs,
    /// The payment date (YYYY-MM-DD).
    #[arg(long)]
    date: String,
    /// What the challan deposits beside the tax.
    #[command(flatten)]
    deposit: DepositArgs,
}

/// What a challan deposits beside the tax (`tds pay` and `tds challan`).
#[derive(Debug, Args)]
pub(crate) struct DepositArgs {
    /// The ledger, by name, debited with the paise that make the tax a whole rupee.
    #[arg(long)]
    rounding_ledger: Option<String>,
    /// Interest on the challan, in rupees (0: none was due, or it is on another challan).
    #[arg(long)]
    interest: Option<i64>,
    /// Late-filing fee on the challan, in rupees.
    #[arg(long)]
    fee: Option<i64>,
    /// The ledger, by name, debited with the interest and the fee.
    #[arg(long)]
    charges_ledger: Option<String>,
}

impl DepositArgs {
    /// The details given, over `kept` (what the payment already holds); `None` when no flag is
    /// given.
    fn details(
        &self,
        books: &Books,
        kept: Option<DepositDetails>,
    ) -> Result<Option<DepositDetails>, ExitCode> {
        if self.rounding_ledger.is_none()
            && self.interest.is_none()
            && self.fee.is_none()
            && self.charges_ledger.is_none()
        {
            return Ok(None);
        }
        let ledger = |name: &Option<String>| match name {
            None => Ok(None),
            Some(n) => match ledger_named(books, n) {
                Some(id) => Ok(Some(id)),
                None => Err(refuse(
                    "Challan deposit",
                    &format!("no ledger is named {n}"),
                )),
            },
        };
        let money = |rupees: Option<i64>| match rupees {
            None => Ok(None),
            Some(r) => match r.checked_mul(100) {
                Some(p) => Ok(Some(Paise::new(p))),
                None => Err(refuse("Challan deposit", "the amount is too large")),
            },
        };
        let kept = kept.unwrap_or_default();
        Ok(Some(DepositDetails {
            rounding_ledger: ledger(&self.rounding_ledger)?.or(kept.rounding_ledger),
            interest: money(self.interest)?.or(kept.interest),
            fee: money(self.fee)?.or(kept.fee),
            charges_ledger: ledger(&self.charges_ledger)?.or(kept.charges_ledger),
        }))
    }
}

/// Arguments of `tds challan`.
#[derive(Debug, Args)]
pub(crate) struct ChallanArgs {
    /// The company file.
    file: PathBuf,
    /// The payment voucher's id.
    #[arg(long)]
    payment: u64,
    /// BSR code of the bank branch.
    #[arg(long)]
    bsr: String,
    /// Challan serial number.
    #[arg(long)]
    challan: String,
    /// Challan date (YYYY-MM-DD).
    #[arg(long)]
    challan_date: String,
    /// Cheque or demand draft number, in full, when the tax was paid by one.
    #[arg(long)]
    cheque: Option<String>,
    /// Cheque or demand draft date (YYYY-MM-DD).
    #[arg(long)]
    cheque_date: Option<String>,
    /// What the challan deposits beside the tax.
    #[command(flatten)]
    deposit: DepositArgs,
}

/// Arguments of `tds challans`.
#[derive(Debug, Args)]
pub(crate) struct ChallansArgs {
    /// The company file.
    file: PathBuf,
    /// TDS or TCS.
    #[arg(long, value_enum)]
    tax: TaxFlag,
    /// Every stat payment, not only those still to reconcile.
    #[arg(long)]
    all: bool,
}

/// Arguments of `tds outstandings`.
#[derive(Debug, Args)]
pub(crate) struct OutstandingsArgs {
    /// The company file.
    file: PathBuf,
    /// TDS or TCS.
    #[arg(long, value_enum)]
    tax: TaxFlag,
    /// The report date (YYYY-MM-DD).
    #[arg(long)]
    on: String,
}

/// Arguments of `tds return`.
#[derive(Debug, Args)]
pub(crate) struct ReturnArgs {
    /// The company file.
    file: PathBuf,
    /// TDS or TCS.
    #[arg(long, value_enum)]
    tax: TaxFlag,
    /// The financial year, by the year it starts in (2025 for 2025-26).
    #[arg(long)]
    year: i32,
    /// The quarter, 1 to 4 (1 is April to June).
    #[arg(long)]
    quarter: u8,
    /// TDS: the Form 27Q (Form 144) rows of sums to non-residents, not Form 26Q (Form 140).
    #[arg(long)]
    non_resident: bool,
}

/// Prints an unsupported outcome and returns exit code 2, or passes the value on.
fn value<T>(out: Outcome<T>) -> Result<T, ExitCode> {
    match out {
        Outcome::Value(v) => Ok(v),
        Outcome::Unsupported(u) => {
            eprintln!("unsupported: {}: {}", u.what, u.reason);
            Err(ExitCode::from(EXIT_COULD_NOT_RUN))
        }
    }
}

/// Prints a refusal of the command line's own and returns exit code 2.
fn refuse(what: &str, reason: &str) -> ExitCode {
    eprintln!("unsupported: {what}: {reason}");
    ExitCode::from(EXIT_COULD_NOT_RUN)
}

macro_rules! take {
    ($e:expr) => {
        match value($e) {
            Ok(v) => v,
            Err(code) => return Ok(code),
        }
    };
}

/// Runs one `tds` subcommand.
pub(crate) fn run(cmd: &TdsCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        TdsCmd::Deductor(a) => deductor(a),
        TdsCmd::Ledger(a) => ledger(a),
        TdsCmd::Ledgers(a) => ledgers(a),
        TdsCmd::Working(a) => working(a),
        TdsCmd::Pay(a) => pay(a),
        TdsCmd::Challan(a) => challan(a),
        TdsCmd::Challans(a) => challans(a),
        TdsCmd::Outstandings(a) => outstandings(a),
        TdsCmd::Imported(a) => imported(a),
        TdsCmd::Return(a) => quarterly_return(a),
        TdsCmd::Statement(a) => statement(a),
    }
}

/// Rupees with two decimals.
/// How `--sale-of-goods` names a buyer's receipt collection.
fn receipt_collection_code(c: ReceiptCollection) -> &'static str {
    match c {
        ReceiptCollection::NotApplicable => "not_applicable",
        ReceiptCollection::Collect => "collect",
        ReceiptCollection::BuyerDeductsTds => "buyer_deducts_tds",
    }
}

fn rupees(p: Paise) -> String {
    format!("{:.2}", p.to_rupees())
}

/// A rate in per cent, without trailing zeros.
fn percent(r: Rate) -> String {
    r.0.normalize().to_string()
}

/// How the rate was chosen; a non-filer's section is s.206AB for TDS and s.206CCA for TCS.
fn basis(b: RateBasis, tax: TaxKind) -> &'static str {
    match b {
        RateBasis::Normal => "normal",
        RateBasis::NoPan => "no PAN",
        RateBasis::NonFiler => match tax {
            TaxKind::Tds => "s.206AB non-filer",
            TaxKind::Tcs => "s.206CCA non-filer",
        },
        RateBasis::LowerCertificate => "lower certificate",
    }
}

fn office_code(o: DeductorOffice) -> &'static str {
    match o {
        DeductorOffice::Government => "government",
        DeductorOffice::Other => "other",
    }
}

fn books(api: &Api) -> anyhow::Result<Outcome<Books>> {
    api.books().context("cannot read the company file")
}

fn ledger_named(books: &Books, name: &str) -> Option<LedgerId> {
    books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == name)
        .map(|l| l.id)
}

fn ledger_name(books: &Books, id: LedgerId) -> String {
    books
        .masters
        .ledgers
        .get(&id)
        .map_or_else(|| format!("ledger {}", id.0), |l| l.name.clone())
}

#[allow(
    clippy::too_many_lines,
    reason = "the deductor answers in the order the help lists them, then the Government details"
)]
fn deductor(a: &DeductorArgs) -> anyhow::Result<ExitCode> {
    let kind = a.tax.kind();
    let any_flag = a.tan.is_some()
        || a.status.is_some()
        || a.office.is_some()
        || a.name.is_some()
        || a.designation.is_some();
    let answers = match deductor_answers(a, kind) {
        Ok(answers) => answers,
        Err(code) => return Ok(code),
    };
    if !any_flag && !a.off && !a.contact.any() && !answers.any() {
        show_deductor(&open_company(&a.file)?, kind)?;
        return Ok(ExitCode::SUCCESS);
    }
    let mut api = open_company_for_changes(&a.file)?;
    if a.off {
        take!(api.set_deductor_details(kind, None)?);
        println!("{} turned off", kind.label());
        return Ok(ExitCode::SUCCESS);
    }
    let stored = api.deductor_details(kind)?;
    if !any_flag {
        let Some(mut details) = stored else {
            return Ok(refuse(
                "Deductor details",
                "the tax is not enabled; give --tan, --status, --office and --name first",
            ));
        };
        if let Err(code) = a.contact.apply(&mut details.statement) {
            return Ok(code);
        }
        if let Err(code) = answers.apply(&mut details) {
            return Ok(code);
        }
        take!(api.set_deductor_details(kind, Some(&details))?);
        println!("{} details saved", kind.label());
        return Ok(ExitCode::SUCCESS);
    }
    let (Some(tan), Some(status), Some(office), Some(name)) =
        (&a.tan, &a.status, a.office, &a.name)
    else {
        return Ok(refuse(
            "Deductor details",
            "give --tan, --status, --office and --name together",
        ));
    };
    let Some(status) = DeductorStatus::from_code(status) else {
        return Ok(refuse("Deductor status", "not a known status code"));
    };
    let (contact, buyer_years, seller_years, bank, government_challan, government, income_tax) =
        stored.map_or_else(Default::default, |d| {
            (
                d.statement,
                d.buyer_years,
                d.seller_years,
                d.bank,
                d.government_challan,
                d.government,
                d.income_tax,
            )
        });
    let mut details = DeductorDetails {
        tan: tan.clone(),
        status,
        office: office.office(),
        responsible_name: name.clone(),
        responsible_designation: a.designation.clone().unwrap_or_default(),
        buyer_years,
        seller_years,
        statement: contact,
        bank,
        government_challan,
        government,
        income_tax,
    };
    if let Err(code) = a.contact.apply(&mut details.statement) {
        return Ok(code);
    }
    if let Err(code) = answers.apply(&mut details) {
        return Ok(code);
    }
    take!(api.set_deductor_details(kind, Some(&details))?);
    println!("{} details saved", kind.label());
    Ok(ExitCode::SUCCESS)
}

impl OfficeFlag {
    /// The office the flag names.
    const fn office(self) -> DeductorOffice {
        match self {
            Self::Government => DeductorOffice::Government,
            Self::Other => DeductorOffice::Other,
        }
    }
}

/// Prints the company's stored details for `kind`.
fn show_deductor(api: &Api, kind: TaxKind) -> anyhow::Result<()> {
    match api.deductor_details(kind)? {
        None => println!("{} is not enabled for this company", kind.label()),
        Some(d) => {
            println!("tax\t{}", kind.label());
            println!("TAN\t{}", d.tan);
            println!("status\t{}", d.status.code());
            println!("office\t{}", office_code(d.office));
            if d.office == DeductorOffice::Government {
                let how = match d.government_challan {
                    None => "not answered",
                    Some(true) => "with an income-tax challan",
                    Some(false) => "without an income-tax challan",
                };
                println!("government office deposits\t{how}");
                print_government(&d.government);
            }
            println!("responsible person\t{}", d.responsible_name);
            println!("designation\t{}", d.responsible_designation);
            print_income_tax(&d.income_tax);
            print_contact(&d.statement);
            for (year, answer) in &d.buyer_years {
                let label = FinancialYear::april(*year)
                    .map_or_else(|_| year.to_string(), FinancialYear::label);
                println!("buyer {label}\t{}", if *answer { "yes" } else { "no" });
            }
            for (year, answer) in &d.seller_years {
                let label = FinancialYear::april(*year)
                    .map_or_else(|_| year.to_string(), FinancialYear::label);
                println!("seller {label}\t{}", if *answer { "yes" } else { "no" });
            }
            if kind == TaxKind::Tds {
                println!("bank\t{}", if d.bank { "yes" } else { "no" });
            }
        }
    }
    Ok(())
}

/// The certificate given on the command line, if any.
fn certificate(a: &LedgerArgs) -> anyhow::Result<Option<LowerCertificate>> {
    let Some(number) = &a.certificate else {
        return Ok(None);
    };
    let (Some(rate), Some(from), Some(to)) =
        (&a.certificate_rate, &a.certificate_from, &a.certificate_to)
    else {
        return Err(anyhow!(
            "--certificate needs --certificate-rate, --certificate-from and --certificate-to"
        ));
    };
    let rate = Decimal::from_str(rate)
        .map_err(|e| anyhow!("--certificate-rate must be a number ({e})"))?;
    if rate < Decimal::ZERO || rate > Decimal::ONE_HUNDRED {
        return Err(anyhow!(
            "--certificate-rate must be from 0 to 100 per cent, not {rate}"
        ));
    }
    let from = parse_date("--certificate-from", from)?;
    let to = parse_date("--certificate-to", to)?;
    if to < from {
        return Err(anyhow!(
            "--certificate-to ({to}) is before --certificate-from ({from})"
        ));
    }
    Ok(Some(LowerCertificate {
        number: number.clone(),
        rate: Rate(rate),
        from,
        to,
    }))
}

/// The deductee's age given with `--age`.
fn payee_age(text: &str) -> Result<PayeeAge, ExitCode> {
    match text {
        "not_recorded" => Ok(PayeeAge::NotRecorded),
        "not_individual" => Ok(PayeeAge::NotAnIndividual),
        date => parse_date("--age", date)
            .map(PayeeAge::BornOn)
            .map_err(|_| {
                refuse(
                    "Age",
                    "give --age as a date of birth (YYYY-MM-DD), not_individual or not_recorded",
                )
            }),
    }
}

/// The deductee or buyer type given with `--deductee-type`.
fn deductee_type(a: &LedgerArgs) -> Result<DeducteeType, ExitCode> {
    a.deductee_type
        .as_deref()
        .and_then(DeducteeType::from_code)
        .ok_or_else(|| {
            refuse(
                "Deductee type",
                "give --deductee-type individual_huf, company, firm or other",
            )
        })
}

/// Says that a code is not one of `codes`, and lists them.
fn unknown_code(codes: &[&str]) -> String {
    format!("not a known code; the codes are {}", codes.join(", "))
}

fn tds_role(
    a: &LedgerArgs,
    current: Option<&TdsLedgerRole>,
) -> anyhow::Result<Result<Option<TdsLedgerRole>, ExitCode>> {
    let nature = match a.nature.as_deref().map(TdsNature::from_code) {
        Some(None) => {
            let codes = TdsNature::ALL.map(TdsNature::code);
            return Ok(Err(refuse("Nature of payment", &unknown_code(&codes))));
        }
        Some(Some(n)) => Some(n),
        None => None,
    };
    let cert = certificate(a)?;
    if a.sale_of_goods.is_some() {
        return Ok(Err(refuse(
            "Sale of goods",
            "--sale-of-goods is for a TCS buyer (--tax tcs --role buyer)",
        )));
    }
    let non_filer = match non_filer_answer(
        a,
        matches!(a.role, RoleFlag::Deductee),
        "a deductee (--role deductee) or a TCS buyer",
    ) {
        Ok(n) => n,
        Err(code) => return Ok(Err(code)),
    };
    if a.age.is_some() && !matches!(a.role, RoleFlag::Deductee) {
        return Ok(Err(refuse(
            "Age",
            "--age is for a deductee (--role deductee)",
        )));
    }
    if non_resident_flags(a) && !matches!(a.role, RoleFlag::Deductee) {
        return Ok(Err(refuse(
            NON_RESIDENT_FLAGS,
            "they are for a deductee (--role deductee)",
        )));
    }
    Ok(match a.role {
        RoleFlag::None => Ok(None),
        RoleFlag::Deductee => match deductee_type(a) {
            Err(code) => Err(code),
            Ok(deductee) => deductee_role(a, current, deductee, cert, nature, non_filer),
        },
        RoleFlag::Expense => match nature {
            Some(nature) => Ok(Some(TdsLedgerRole::Expense { nature })),
            None => Err(refuse(
                "Nature of payment",
                "give --nature for an expense ledger",
            )),
        },
        RoleFlag::Duty => Ok(Some(TdsLedgerRole::Duty { nature })),
        RoleFlag::Buyer | RoleFlag::Goods => Err(refuse(
            "TDS ledger role",
            "buyer and goods are TCS roles; use deductee, expense, duty or none",
        )),
    })
}

/// A deductee role from `tds ledger`, keeping the stored certificates, age and s.206AB answers
/// that the flags do not change.
fn deductee_role(
    a: &LedgerArgs,
    current: Option<&TdsLedgerRole>,
    deductee: DeducteeType,
    cert: Option<LowerCertificate>,
    nature: Option<TdsNature>,
    non_filer: Option<(i32, bool)>,
) -> Result<Option<TdsLedgerRole>, ExitCode> {
    let (mut certificates, stored_age, mut non_filer_years, mut non_resident) = match current {
        Some(TdsLedgerRole::Deductee {
            certificates,
            age,
            non_filer_years,
            non_resident,
            ..
        }) => (
            certificates.clone(),
            *age,
            non_filer_years.clone(),
            *non_resident,
        ),
        Some(TdsLedgerRole::Expense { .. } | TdsLedgerRole::Duty { .. }) | None => (
            Vec::new(),
            PayeeAge::NotRecorded,
            std::collections::BTreeMap::new(),
            NonResidentAnswers::default(),
        ),
    };
    if let Some(kind) = a.non_resident_income {
        non_resident.income = Some(match kind {
            NonResidentIncomeFlag::OtherIncome => NonResidentIncome::OtherIncome,
            NonResidentIncomeFlag::ForeignCurrencyInterest => {
                NonResidentIncome::ForeignCurrencyInterest
            }
            NonResidentIncomeFlag::Royalty => NonResidentIncome::Royalty,
            NonResidentIncomeFlag::RoyaltyBefore1976 => {
                NonResidentIncome::RoyaltyAgreementBefore1976
            }
            NonResidentIncomeFlag::TechnicalServices => NonResidentIncome::TechnicalServices,
            NonResidentIncomeFlag::TechnicalServicesBefore1976 => {
                NonResidentIncome::TechnicalServicesAgreementBefore1976
            }
            NonResidentIncomeFlag::DividendProviso => NonResidentIncome::DividendProviso,
            NonResidentIncomeFlag::OtherDividend => NonResidentIncome::OtherDividend,
            NonResidentIncomeFlag::InvestmentIncome => NonResidentIncome::InvestmentIncome,
        });
    }
    if let Some(t) = a.treaty_claimed {
        non_resident.treaty_claimed = Some(t.yes());
    }
    if let Some(w) = a.within_surcharge_threshold {
        non_resident.within_surcharge_threshold = Some(w.yes());
    }
    if let Some(b) = a.surcharge_band {
        non_resident.past_threshold = Some(b.band());
    }
    let age = match a.age.as_deref().map(payee_age) {
        None => stored_age,
        Some(Ok(age)) => age,
        Some(Err(code)) => return Err(code),
    };
    match (cert, nature) {
        (Some(certificate), Some(nature)) => {
            certificates.retain(|c| c.nature != nature || !c.certificate.replaced_by(&certificate));
            certificates.push(NatureCertificate {
                nature,
                certificate,
            });
        }
        (Some(_), None) => {
            return Err(refuse(
                "Lower deduction certificate",
                "give the nature of payment it is for with --nature",
            ));
        }
        (None, _) => {}
    }
    if let Some((year, answer)) = non_filer {
        non_filer_years.insert(year, answer);
    }
    Ok(Some(TdsLedgerRole::Deductee {
        deductee,
        certificates,
        age,
        non_filer_years,
        non_resident,
    }))
}

/// The buyer-only answers of `tds ledger --tax tcs`, refused on another role: the s.206CCA
/// answer for a year, if given.
/// Whether any answer for a party outside India is given.
fn non_resident_flags(a: &LedgerArgs) -> bool {
    a.non_resident_income.is_some()
        || a.treaty_claimed.is_some()
        || a.within_surcharge_threshold.is_some()
        || a.surcharge_band.is_some()
}

/// The flags for a party outside India, as a refusal names them.
const NON_RESIDENT_FLAGS: &str =
    "--non-resident-income, --treaty-claimed, --within-surcharge-threshold and --surcharge-band";

fn buyer_answers(a: &LedgerArgs) -> Result<Option<(i32, bool)>, ExitCode> {
    let buyer = matches!(a.role, RoleFlag::Buyer);
    if non_resident_flags(a) {
        return Err(refuse(NON_RESIDENT_FLAGS, "they are for a TDS deductee"));
    }
    if a.sale_of_goods.is_some() && !buyer {
        return Err(refuse(
            "Sale of goods",
            "--sale-of-goods is for a buyer (--role buyer)",
        ));
    }
    non_filer_answer(a, buyer, "a buyer (--role buyer) or a TDS deductee")
}

/// The s.206AB or s.206CCA answer for a year, if given; refused unless `party` (the role takes
/// it), the refusal naming `takes` as the roles that do.
fn non_filer_answer(
    a: &LedgerArgs,
    party: bool,
    takes: &str,
) -> Result<Option<(i32, bool)>, ExitCode> {
    let non_filer = a.non_filer_year.zip(a.non_filer.map(YesNo::yes));
    if non_filer.is_some() && !party {
        return Err(refuse(
            "Specified person",
            &format!("--non-filer is for {takes}"),
        ));
    }
    if let Some((year, _)) = non_filer
        && FinancialYear::april(year).is_err()
    {
        return Err(refuse(
            "Specified person year",
            "not a year the calendar can hold",
        ));
    }
    Ok(non_filer)
}

/// Adds a buyer's certificate, in place of those it replaces.
fn add_goods_certificate(
    all: &mut Vec<GoodsCertificate>,
    nature: TcsNature,
    certificate: LowerCertificate,
) {
    all.retain(|c| c.nature != nature || !c.certificate.replaced_by(&certificate));
    all.push(GoodsCertificate {
        nature,
        certificate,
    });
}

fn tcs_role(
    a: &LedgerArgs,
    current: Option<&TcsLedgerRole>,
) -> anyhow::Result<Result<Option<TcsLedgerRole>, ExitCode>> {
    let nature = match a.nature.as_deref().map(TcsNature::from_code) {
        Some(None) => {
            let codes = TcsNature::ALL.map(TcsNature::code);
            return Ok(Err(refuse("Nature of goods", &unknown_code(&codes))));
        }
        Some(Some(n)) => Some(n),
        None => None,
    };
    let cert = certificate(a)?;
    let non_filer = match buyer_answers(a) {
        Ok(n) => n,
        Err(code) => return Ok(Err(code)),
    };
    Ok(match a.role {
        RoleFlag::None => Ok(None),
        RoleFlag::Buyer => match deductee_type(a) {
            Err(code) => Err(code),
            Ok(buyer) => {
                let (mut certificates, sale_of_goods, mut non_filer_years) = match current {
                    Some(TcsLedgerRole::Buyer {
                        certificates,
                        sale_of_goods,
                        non_filer_years,
                        ..
                    }) => (
                        certificates.clone(),
                        *sale_of_goods,
                        non_filer_years.clone(),
                    ),
                    Some(TcsLedgerRole::Goods { .. } | TcsLedgerRole::Duty { .. }) | None => (
                        Vec::new(),
                        ReceiptCollection::NotApplicable,
                        std::collections::BTreeMap::new(),
                    ),
                };
                match (cert, nature) {
                    (Some(certificate), Some(nature)) => {
                        add_goods_certificate(&mut certificates, nature, certificate);
                    }
                    (Some(_), None) => {
                        return Ok(Err(refuse(
                            "Lower collection certificate",
                            "give the nature of goods it is for with --nature",
                        )));
                    }
                    (None, _) => {}
                }
                Ok(Some(TcsLedgerRole::Buyer {
                    buyer,
                    manufacturing_declaration: a.manufacturing_declaration,
                    certificates,
                    sale_of_goods: a
                        .sale_of_goods
                        .map_or(sale_of_goods, SaleOfGoodsFlag::collection),
                    non_filer_years: {
                        if let Some((year, answer)) = non_filer {
                            non_filer_years.insert(year, answer);
                        }
                        non_filer_years
                    },
                }))
            }
        },
        RoleFlag::Goods => match nature {
            Some(nature) => Ok(Some(TcsLedgerRole::Goods { nature })),
            None => Err(refuse(
                "Nature of goods",
                "give --nature for a goods ledger",
            )),
        },
        RoleFlag::Duty => Ok(Some(TcsLedgerRole::Duty { nature })),
        RoleFlag::Deductee | RoleFlag::Expense => Err(refuse(
            "TCS ledger role",
            "deductee and expense are TDS roles; use buyer, goods, duty or none",
        )),
    })
}

/// A TCS buyer's surcharge answer for a year, from `--surcharge-year`,
/// `--within-surcharge-threshold` and `--surcharge-band`.
fn tcs_surcharge_flags(a: &LedgerArgs) -> Result<Option<(i32, TcsSurchargeAnswer)>, ExitCode> {
    let Some(year) = a.surcharge_year else {
        return if a.surcharge_band.is_some() {
            Err(refuse(
                "--surcharge-band",
                "give the year with --surcharge-year",
            ))
        } else {
            Ok(None)
        };
    };
    let Some(within) = a.within_surcharge_threshold else {
        return Err(refuse(
            "--surcharge-year",
            "give --within-surcharge-threshold yes or no for that year",
        ));
    };
    Ok(Some((
        year,
        TcsSurchargeAnswer {
            within_surcharge_threshold: within.yes(),
            past_threshold: a.surcharge_band.map(SurchargeBandFlag::band),
        },
    )))
}

fn ledger(a: &LedgerArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company_for_changes(&a.file)?;
    let books = take!(books(&api)?);
    let Some(id) = ledger_named(&books, &a.ledger) else {
        return Ok(refuse(
            "Ledger",
            &format!("no ledger is named {}", a.ledger),
        ));
    };
    if a.permanent_establishment.is_some() && !matches!(a.tax, TaxFlag::Tcs) {
        return Ok(refuse(
            "--permanent-establishment",
            "is for a TCS buyer (--tax tcs)",
        ));
    }
    let transporter = a.transporter_year.zip(a.transporter.map(YesNo::yes));
    if transporter.is_some()
        && !(matches!(a.tax, TaxFlag::Tds) && matches!(a.role, RoleFlag::Deductee))
    {
        return Ok(refuse(
            "--transporter",
            "is for a TDS deductee (--tax tds --role deductee)",
        ));
    }
    match a.tax {
        TaxFlag::Tds => {
            let roles = api.tds_ledger_roles()?;
            let role = match tds_role(a, roles.get(&id))? {
                Ok(r) => r,
                Err(code) => return Ok(code),
            };
            take!(api.set_tds_ledger_role(id, role.as_ref())?);
            if let Some((year, held)) = transporter {
                take!(api.set_tds_transporter(id, year, held)?);
            }
        }
        TaxFlag::Tcs => {
            let roles = api.tcs_ledger_roles()?;
            let role = match tcs_role(a, roles.get(&id))? {
                Ok(r) => r,
                Err(code) => return Ok(code),
            };
            take!(api.set_tcs_ledger_role(id, role.as_ref())?);
            if let Some(answer) = a.permanent_establishment {
                take!(api.set_tcs_permanent_establishment(id, Some(answer.yes()))?);
            }
            match tcs_surcharge_flags(a) {
                Ok(Some((year, answer))) => {
                    take!(api.set_tcs_surcharge_answer(id, year, Some(answer))?);
                }
                Ok(None) => {}
                Err(code) => return Ok(code),
            }
        }
    }
    println!("{} role of {} saved", a.tax.kind().label(), a.ledger);
    Ok(ExitCode::SUCCESS)
}

fn ledgers(a: &TaxArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&a.file)?;
    let books = take!(books(&api)?);
    let opt = |code: Option<&'static str>| code.unwrap_or("any");
    match a.tax {
        TaxFlag::Tds => {
            for (id, role) in api.tds_ledger_roles()? {
                let name = ledger_name(&books, id);
                match role {
                    TdsLedgerRole::Deductee {
                        deductee,
                        certificates,
                        age,
                        non_filer_years,
                        non_resident,
                    } => {
                        println!("{name}\tdeductee\t{}", deductee.code());
                        match age {
                            PayeeAge::NotRecorded => {}
                            PayeeAge::NotAnIndividual => println!("{name}\tage\tnot_individual"),
                            PayeeAge::BornOn(born) => println!("{name}\tborn\t{born}"),
                        }
                        print_non_filer(&name, &non_filer_years);
                        print_non_resident(&name, non_resident);
                        for c in certificates {
                            println!(
                                "{name}\tcertificate\t{}\t{}\t{}\t{}\t{}",
                                c.nature.code(),
                                c.certificate.number,
                                percent(c.certificate.rate),
                                c.certificate.from,
                                c.certificate.to
                            );
                        }
                    }
                    TdsLedgerRole::Expense { nature } => {
                        println!("{name}\texpense\t{}", nature.code());
                    }
                    TdsLedgerRole::Duty { nature } => {
                        println!("{name}\tduty\t{}", opt(nature.map(TdsNature::code)));
                    }
                }
            }
            for (id, years) in api.tds_transporters()? {
                for year in years {
                    println!("{}\ttransporter\t{year}", ledger_name(&books, id));
                }
            }
        }
        TaxFlag::Tcs => {
            for (id, role) in api.tcs_ledger_roles()? {
                print_tcs_role(&ledger_name(&books, id), role);
            }
            for (id, years) in api.tcs_surcharge_answers()? {
                for (year, a) in years {
                    let band = a
                        .past_threshold
                        .map_or(String::new(), |b| format!(" {b:?}"));
                    let within = if a.within_surcharge_threshold {
                        "yes"
                    } else {
                        "no"
                    };
                    println!(
                        "{}\tsurcharge {year}\twithin threshold {within}{band}",
                        ledger_name(&books, id)
                    );
                }
            }
            for (id, answer) in api.tcs_permanent_establishments()? {
                let word = if answer { "yes" } else { "no" };
                println!(
                    "{}\tpermanent establishment\t{word}",
                    ledger_name(&books, id)
                );
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The kind of income a sum to a non-resident is, as `tds ledgers` prints it.
const fn income_code(income: NonResidentIncome) -> &'static str {
    match income {
        NonResidentIncome::OtherIncome => "other_income",
        NonResidentIncome::ForeignCurrencyInterest => "foreign_currency_interest",
        NonResidentIncome::Royalty => "royalty",
        NonResidentIncome::RoyaltyAgreementBefore1976 => "royalty_before1976",
        NonResidentIncome::TechnicalServices => "technical_services",
        NonResidentIncome::TechnicalServicesAgreementBefore1976 => "technical_services_before1976",
        NonResidentIncome::DividendProviso => "dividend_proviso",
        NonResidentIncome::OtherDividend => "other_dividend",
        NonResidentIncome::InvestmentIncome => "investment_income",
    }
}

/// The answers for a party outside India, one line each, as `tds ledger` takes them.
fn print_non_resident(name: &str, a: NonResidentAnswers) {
    let yes_no = |b: bool| if b { "yes" } else { "no" };
    if let Some(income) = a.income {
        println!("{name}\tnon-resident income\t{}", income_code(income));
    }
    if let Some(t) = a.treaty_claimed {
        println!("{name}\ttreaty claimed\t{}", yes_no(t));
    }
    if let Some(w) = a.within_surcharge_threshold {
        println!("{name}\twithin surcharge threshold\t{}", yes_no(w));
    }
    if let Some(b) = a.past_threshold {
        println!("{name}\tsurcharge band\t{}", band_code(b));
    }
}

/// Prints a ledger's TCS role lines for `tds ledgers`.
/// One line per answered year of a party's s.206AB or s.206CCA answer.
fn print_non_filer(name: &str, years: &std::collections::BTreeMap<i32, bool>) {
    for (year, answer) in years {
        let label =
            FinancialYear::april(*year).map_or_else(|_| year.to_string(), FinancialYear::label);
        println!(
            "{name}\tnon-filer {label}\t{}",
            if *answer { "yes" } else { "no" }
        );
    }
}

fn print_tcs_role(name: &str, role: TcsLedgerRole) {
    match role {
        TcsLedgerRole::Buyer {
            buyer,
            manufacturing_declaration,
            certificates,
            sale_of_goods,
            non_filer_years,
        } => {
            let decl = if manufacturing_declaration {
                "manufacturing declaration"
            } else {
                "-"
            };
            println!("{name}\tbuyer\t{}\t{decl}", buyer.code());
            println!(
                "{name}\tsale of goods\t{}",
                receipt_collection_code(sale_of_goods)
            );
            print_non_filer(name, &non_filer_years);
            for c in certificates {
                println!(
                    "{name}\tcertificate\t{}\t{}\t{}\t{}\t{}",
                    c.nature.code(),
                    c.certificate.number,
                    percent(c.certificate.rate),
                    c.certificate.from,
                    c.certificate.to
                );
            }
        }
        TcsLedgerRole::Goods { nature } => {
            println!("{name}\tgoods\t{}", nature.code());
        }
        TcsLedgerRole::Duty { nature } => {
            println!("{name}\tduty\t{}", nature.map_or("any", TcsNature::code));
        }
    }
}

/// One TDS working; a voucher of several natures of payment prints one after another.
fn print_tds_working(books: &Books, w: &ledgerly_api::tds::rules::TdsWorking) {
    println!("act\t{}", w.regime.label());
    println!("nature\t{}", w.nature.code());
    println!("section\t{}", w.section);
    println!("citation\t{}", w.citation);
    println!("deductee\t{}", w.deductee.code());
    println!("rate\t{}", percent(w.rate));
    println!("rate basis\t{}", basis(w.rate_basis, TaxKind::Tds));
    println!("certificate\t{}", w.certificate.as_deref().unwrap_or("-"));
    println!("base\t{}", rupees(w.base));
    let period = if w.nature.limited_by_month() {
        "month"
    } else {
        "year"
    };
    println!("{period} total\t{}", rupees(w.year_total));
    println!("tax on bill\t{}", rupees(w.tax_on_bill));
    for c in &w.catch_up {
        println!(
            "catch-up\t{}\t{}\t{}\t{}\t{}",
            c.id,
            c.date,
            rupees(c.amount),
            rupees(c.tax),
            c.id.parse()
                .map_or_else(|_| c.id.clone(), |id| shown_name(books, VoucherId(id)))
        );
    }
    if let Some(nr) = &w.non_resident {
        println!("income-tax\t{}", rupees(nr.income_tax));
        println!("surcharge\t{}", rupees(nr.surcharge));
        println!("cess\t{}", rupees(nr.cess));
    }
    if let Some(said) = w.paid_back {
        println!(
            "advance paid back\t{}",
            ledgerly_api::tds::voucher::paid_back_text(said).replace('_', " ")
        );
    }
    println!("tax\t{}", rupees(w.total_tax));
    let status = match w.status {
        DeductionStatus::Deducted => "deducted",
        DeductionStatus::BelowThreshold => "below threshold",
        DeductionStatus::NotRequired => "not required",
        DeductionStatus::Transporter => "transporter's declaration held",
    };
    println!("status\t{status}");
}

fn working(a: &WorkingArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&a.file)?;
    let books = take!(books(&api)?);
    let Some(v) = books.vouchers.get(&VoucherId(a.voucher)) else {
        return Ok(refuse(
            "Voucher",
            &format!("there is no voucher {}", a.voucher),
        ));
    };
    match a.tax {
        TaxFlag::Tds => match stored_tds_workings(v) {
            None => println!("no TDS working is stored on voucher {}", a.voucher),
            Some(Err(text)) => return Ok(refuse("TDS working", &text)),
            Some(Ok(all)) => all.iter().for_each(|w| print_tds_working(&books, w)),
        },
        TaxFlag::Tcs => match stored_tcs_working(v) {
            None => println!("no TCS working is stored on voucher {}", a.voucher),
            Some(Err(text)) => return Ok(refuse("TCS working", &text)),
            Some(Ok(w)) => {
                println!("act\t{}", w.regime.label());
                println!("nature\t{}", w.nature.code());
                println!("section\t{}", w.section);
                println!("citation\t{}", w.citation);
                println!("buyer\t{}", w.buyer.code());
                println!("rate\t{}", percent(w.rate));
                println!("rate basis\t{}", basis(w.rate_basis, TaxKind::Tcs));
                println!("certificate\t{}", w.certificate.as_deref().unwrap_or("-"));
                println!("base\t{}", rupees(w.base));
                if let Some(taxed) = w.taxed {
                    println!("taxed\t{}", rupees(taxed));
                }
                println!("tax\t{}", rupees(w.tax));
                let status = match w.status {
                    TcsStatus::Collected => "collected",
                    TcsStatus::ManufacturingDeclaration => "manufacturing declaration",
                    TcsStatus::BelowThreshold => "below threshold",
                    TcsStatus::BuyerDeductedTds => "buyer deducted TDS",
                };
                println!("status\t{status}");
            }
        },
    }
    Ok(ExitCode::SUCCESS)
}

fn pay(a: &PayArgs) -> anyhow::Result<ExitCode> {
    let from = parse_date("--from", &a.from)?;
    let to = parse_date("--to", &a.to)?;
    let date = parse_date("--date", &a.date)?;
    let mut api = open_company_for_changes(&a.file)?;
    let books = take!(books(&api)?);
    let Some(bank) = ledger_named(&books, &a.bank) else {
        return Ok(refuse("Bank", &format!("no ledger is named {}", a.bank)));
    };
    let paid_from = a.instrument.paid_from(bank)?;
    let deposit = match a.deposit.details(&books, None) {
        Ok(d) => d,
        Err(code) => return Ok(code),
    };
    let answered = deposit.as_ref().is_some_and(|d| d.interest.is_some());
    let draft = take!(api.stat_payment_draft_with(
        a.tax.kind(),
        (from, to),
        &paid_from,
        date,
        // The engine numbers it, above any deleted voucher that a kept record names.
        VoucherId(0),
        deposit,
    )?);
    let result = take!(api.execute(Command::PostVoucher(draft))?);
    let Some(posted) = result.posted else {
        return Err(anyhow!("the payment was not posted"));
    };
    // The amount paid is the bank line of the voucher as stored.
    match posted.ledger_lines.iter().find(|l| l.ledger == bank) {
        Some(line) => println!("posted\t{}\t{}", posted.id.0, rupees(line.amount.amount)),
        None => println!("posted\t{}", posted.id.0),
    }
    if !answered {
        warn_if_late(&api, posted.id)?;
    }
    Ok(ExitCode::SUCCESS)
}

/// Says on standard error what interest a late payment comes to and how to enter it.
fn warn_if_late(api: &Api, payment: VoucherId) -> anyhow::Result<()> {
    if let Outcome::Value(Some(late)) = api.late_deposit(payment)? {
        eprintln!(
            "warning: {}. Enter what the challan shows with `ledgerly tds challan --interest` \
             (0 if none); the statement file is refused until then",
            late.text()
        );
    }
    Ok(())
}

fn challan(a: &ChallanArgs) -> anyhow::Result<ExitCode> {
    let date = parse_date("--challan-date", &a.challan_date)?;
    let cheque = match (&a.cheque, &a.cheque_date) {
        (None, None) => None,
        (Some(number), Some(on)) => Some(ChequeDetails {
            number: number.clone(),
            date: parse_date("--cheque-date", on)?,
        }),
        (Some(_), None) | (None, Some(_)) => {
            return Ok(refuse(
                "Cheque/DD",
                "give both --cheque and --cheque-date, or neither",
            ));
        }
    };
    let details = ChallanDetails {
        bsr_code: a.bsr.clone(),
        challan_number: a.challan.clone(),
        challan_date: date,
        cheque,
    };
    let mut api = open_company_for_changes(&a.file)?;
    let payment = VoucherId(a.payment);
    let books = take!(books(&api)?);
    let kept = books
        .vouchers
        .get(&payment)
        .and_then(stored_challan)
        .and_then(Result::ok)
        .and_then(|c| c.deposit);
    let answered =
        kept.as_ref().is_some_and(|d| d.interest.is_some()) || a.deposit.interest.is_some();
    let deposit = match a.deposit.details(&books, kept) {
        Ok(d) => d,
        Err(code) => return Ok(code),
    };
    take!(api.reconcile_challan(payment, &details)?);
    if let Some(deposit) = deposit {
        take!(api.set_deposit(payment, &deposit)?);
    }
    if !answered {
        warn_if_late(&api, payment)?;
    }
    println!("challan details saved on voucher {}", a.payment);
    Ok(ExitCode::SUCCESS)
}

fn challans(a: &ChallansArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&a.file)?;
    let payments = take!(api.stat_payments(a.tax.kind())?);
    let books = take!(books(&api)?);
    println!(
        "payment\tdate\tamount\tBSR code\tchallan\tchallan date\tcheque/DD\tcheque/DD date\tname"
    );
    for p in payments
        .iter()
        .filter(|p| a.all || !p.challan.is_complete())
    {
        let c = &p.challan;
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            p.payment.0,
            p.date,
            rupees(p.amount),
            opt_text(c.bsr_code.as_deref()),
            opt_text(c.challan_number.as_deref()),
            opt_date(c.challan_date),
            opt_text(c.cheque_number.as_deref()),
            opt_date(c.cheque_date),
            shown_name(&books, p.payment),
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn print_outstandings(books: &Books, o: &Outstandings) {
    println!("tax\t{}", o.tax.label());
    println!("as on\t{}", o.as_of);
    println!("date\tvoucher\tparty\tsection\tdeducted\tpending\tdue\tdays overdue\tname");
    for r in &o.rows {
        let d = &r.deduction;
        let due = match &d.due {
            Outcome::Value(date) => date.to_string(),
            Outcome::Unsupported(u) => format!("unsupported: {}", u.reason),
        };
        let days = r
            .overdue_days
            .map_or_else(|| "-".to_owned(), |n| n.to_string());
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{due}\t{days}\t{}",
            d.date,
            d.voucher.0,
            d.party_name,
            d.section.as_deref().unwrap_or("-"),
            rupees(d.deducted),
            rupees(d.pending),
            shown_name(books, d.voucher),
        );
    }
    for (section, amount) in &o.by_section {
        println!("section\t{section}\t{}", rupees(*amount));
    }
    println!("total\t{}", rupees(o.total_pending));
    match &o.salary {
        Outcome::Value(None) => {}
        Outcome::Value(Some(s)) => println!(
            "tax on salary, not in the total\tpending {}\toverdue {}\tpay it with payroll salary-tax-pay",
            rupees(s.pending),
            s.overdue.map_or_else(|| "-".to_owned(), rupees),
        ),
        Outcome::Unsupported(u) => {
            println!("tax on salary\tunsupported: {}: {}", u.what, u.reason);
        }
    }
}

fn outstandings(a: &OutstandingsArgs) -> anyhow::Result<ExitCode> {
    let on = parse_date("--on", &a.on)?;
    let api = open_company(&a.file)?;
    api.allow_report(ReportFacility::TdsReports, Action::Print)?;
    let o = take!(api.tds_outstandings(a.tax.kind(), on)?);
    print_outstandings(&take!(books(&api)?), &o);
    Ok(ExitCode::SUCCESS)
}

fn opt_text(t: Option<&str>) -> &str {
    t.unwrap_or("-")
}

fn opt_date(d: Option<Date>) -> String {
    d.map_or_else(|| "-".to_owned(), |d| d.to_string())
}

fn print_return(books: &Books, r: &ReturnData) {
    println!("form\t{}", r.form);
    println!("act\t{}", r.regime.label());
    println!("quarter\t{}\t{}", r.from, r.to);
    for d in &r.deductees {
        let challan = d
            .challan
            .as_ref()
            .and_then(|c| c.challan_number.as_deref())
            .unwrap_or("-");
        println!(
            "deductee\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{challan}\t{}",
            d.date,
            d.voucher.0,
            d.party_name,
            d.pan,
            d.section,
            percent(d.rate),
            basis(d.rate_basis, r.tax),
            opt_text(d.certificate.as_deref()),
            rupees(d.amount),
            rupees(d.tax),
            shown_name(books, d.voucher),
        );
        if let Some(x) = &d.abroad {
            println!(
                "abroad\t{}\t{}\t{}\t{}\t{}\t{}",
                d.voucher.0,
                income_code(x.income),
                rupees(x.income_tax),
                rupees(x.surcharge),
                rupees(x.cess),
                if x.country.is_empty() {
                    "-"
                } else {
                    x.country.as_str()
                }
            );
        }
    }
    for c in &r.challans {
        println!(
            "challan\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            c.payment.0,
            c.date,
            opt_text(c.bsr_code.as_deref()),
            opt_text(c.challan_number.as_deref()),
            opt_date(c.challan_date),
            rupees(c.amount),
            c.deductions,
            shown_name(books, c.payment)
        );
    }
    for u in &r.uncertain {
        println!("uncertain\t{u}");
    }
    for u in &r.untaxed {
        println!("no-tax\t{}", u.text());
    }
}

fn quarterly_return(a: &ReturnArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&a.file)?;
    api.allow_report(ReportFacility::TdsReports, Action::Print)?;
    let r = match (a.non_resident, a.tax.kind()) {
        (false, tax) => take!(api.quarterly_return(tax, a.year, a.quarter)?),
        (true, TaxKind::Tds) => take!(api.non_resident_return(a.year, a.quarter)?),
        (true, TaxKind::Tcs) => {
            return Ok(refuse("--non-resident", "is for TDS (Form 27Q or 144)"));
        }
    };
    print_return(&take!(books(&api)?), &r);
    Ok(ExitCode::SUCCESS)
}

fn print_income_tax(it: &DeductorIncomeTax) {
    for (label, value) in [
        ("TAN registration number", &it.tan_registration),
        ("income tax circle/ward", &it.circle_ward),
        ("responsible son/daughter of", &it.responsible_parent),
    ] {
        println!(
            "{label}\t{}",
            if value.is_empty() {
                "-"
            } else {
                value.as_str()
            }
        );
    }
}

fn print_contact(c: &StatementContact) {
    let lines = [
        ("branch", c.branch.clone()),
        ("e-mail", c.email.clone()),
        (
            "phone",
            format!("{} {}", c.phone_country, c.phone).trim().to_owned(),
        ),
        ("responsible PAN", c.responsible_pan.clone()),
        ("responsible address", c.responsible_address.join(", ")),
        (
            "responsible state",
            c.responsible_state
                .map_or_else(String::new, |s| s.name().to_owned()),
        ),
        ("responsible PIN", c.responsible_pin.clone()),
        ("responsible e-mail", c.responsible_email.clone()),
        ("responsible country", c.responsible_country.clone()),
        (
            "responsible mobile",
            format!("{} {}", c.responsible_phone_country, c.responsible_mobile)
                .trim()
                .to_owned(),
        ),
    ];
    for (label, value) in lines {
        println!("{label}\t{}", if value.is_empty() { "-" } else { &value });
    }
}

/// `PAYMENT=TAX,SURCHARGE,CESS`, the amounts in rupees with at most two places.
fn parse_split(text: &str) -> Result<(VoucherId, ChallanSplit), String> {
    let usage = || format!("{text:?} is not PAYMENT=TAX,SURCHARGE,CESS");
    let (payment, amounts) = text.split_once('=').ok_or_else(usage)?;
    let payment = payment.trim().parse::<u64>().map_err(|_| usage())?;
    let parts: Vec<&str> = amounts.split(',').collect();
    let [tax, surcharge, cess] = parts.as_slice() else {
        return Err(usage());
    };
    let amount = |t: &str| -> Result<Paise, String> {
        let d = Decimal::from_str(t.trim()).map_err(|_| usage())?;
        if d.is_sign_negative() || d.round_dp(2) != d {
            return Err(format!(
                "{t:?} must be rupees, not negative, at most two places"
            ));
        }
        d.checked_mul(Decimal::from(100))
            .and_then(|p| i64::try_from(p).ok())
            .map(Paise::new)
            .ok_or_else(|| format!("{t:?} is too large"))
    };
    Ok((
        VoucherId(payment),
        ChallanSplit {
            income_tax: amount(tax)?,
            surcharge: amount(surcharge)?,
            cess: amount(cess)?,
        },
    ))
}

fn imported(a: &ImportedArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company_for_changes(&a.file)?;
    let (from, to) = (parse_date("--from", &a.from)?, parse_date("--to", &a.to)?);
    let found = take!(api.record_unworked_tax(from, to)?);
    println!("working stored\t{}", found.recorded.len());
    for v in &found.differing {
        println!("not as worked out\t{}\t{}\t{}", v.number, v.date, v.reason);
    }
    Ok(ExitCode::SUCCESS)
}

fn statement(a: &StatementArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company(&a.file)?;
    if let Some(d) = &a.date {
        let day = parse_date("--date", d)?;
        api.set_clock(Clock::Fixed(day.midnight().assume_utc()));
    }
    let books = take!(books(&api)?);
    let mut opted_out = BTreeSet::new();
    for name in &a.opted_out {
        let Some(id) = ledger_named(&books, name) else {
            return Ok(refuse("Opted out", &format!("no ledger named {name}")));
        };
        opted_out.insert(id);
    }
    let mut challan_splits = BTreeMap::new();
    for text in &a.challan_split {
        match parse_split(text) {
            Ok((payment, split)) => {
                challan_splits.insert(payment, split);
            }
            Err(reason) => return Ok(refuse("--challan-split", &reason)),
        }
    }
    let options = StatementOptions {
        sequence: a.sequence,
        earlier_regular: a.earlier_regular.yes(),
        previous_token: a.previous_token.clone(),
        address_changed: a.address_changed.yes(),
        responsible_address_changed: a.responsible_address_changed.yes(),
        collectees_confirmed: a.collectees_confirmed,
        opted_out,
        deductees_confirmed: a.deductees_confirmed,
        challan_splits,
        within_limit: a.within_limit,
    };
    let f = match (a.non_resident, a.tax.kind()) {
        (false, tax) => take!(api.statement_file(tax, a.year, a.quarter, &options)?),
        (true, TaxKind::Tds) => {
            take!(api.non_resident_statement_file(a.year, a.quarter, &options)?)
        }
        (true, TaxKind::Tcs) => {
            return Ok(refuse("--non-resident", "is for TDS (Form 27Q or 144)"));
        }
    };
    std::fs::write(&a.out, f.text.as_bytes())
        .with_context(|| format!("cannot write {}", a.out.display()))?;
    println!("form\t{}", f.form);
    println!("file\t{}", a.out.display());
    println!("suggested name\t{}", f.file_name);
    for text in &f.left_out {
        println!("not in the file\t{text}");
    }
    Ok(ExitCode::SUCCESS)
}
