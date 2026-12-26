//! Developer tool: opens the real app window on a fictional company and saves a screenshot of
//! each registered screen state, so the app can be compared with the design mock
//! (`design/mock-v2/`). `design/app-captures/capture.sh` runs it and converts the output.
//!
//! Usage: `cargo run -p ledgerly-app --example ui_snapshots -- <output dir> [--only <substring>]`
//!
//! Each entry in [`shots`] is named by the mock state id it should match (`states.json`) and a
//! theme. It writes `<output dir>/<theme>/<state-id>.ppm` (theme `light`, `dark` or `hc`); convert
//! with `ffmpeg -i in.ppm out.webp`. `--only` keeps the entries whose `<theme>/<state-id>` label
//! contains the substring (several, separated by `|`, keep the entries that match any). The company file is created in the output directory. All names, GSTINs
//! and amounts are fictional; the figures on screen are whatever the engine computes, and this
//! tool asserts none of them.
//!
//! Every shot starts on a fresh shell and a fresh company file ([`Snapshots::reopen`]): nothing a
//! shot opened (a dialog, a toast, a voucher draft, a posted voucher) can reach the next one.
//! Before its keys go in, the tool checks that the shell is on a clean Home ([`Snapshots::clean_home`]:
//! the screen stack at its root, no palette, no comparison dialog, no toast) and stops with a
//! message if it is not.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    clippy::too_many_lines,
    clippy::indexing_slicing,
    reason = "developer tool, not product code: it stops on any setup failure"
)]

mod s111;
mod s111_tds;
mod s112;
mod s30;

use std::collections::VecDeque;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use egui::{Event, Key, Modifiers};
use ledgerly_api::{Api, Command, Password};
use ledgerly_app::shell::{GatewayScreen, ScreenStack, Shell, submit};
use ledgerly_app::theme::ThemeKind;
use ledgerly_app::worker::{ApiWorker, Hold};
use ledgerly_core::{
    Clock, CompanyId, Date, Decimal, GroupId, Gstin, Hsn, LedgerId, Paise, Qty, Rate, SignedAmount,
    StateCode, StockItemId, UnitId, VoucherId, gstin_check_character,
};
use ledgerly_model::seed_groups::reserved_groups;
use ledgerly_model::seed_voucher_types::default_voucher_types;
use ledgerly_model::{
    Address, BankDetails, BaseVoucherKind, BillAllocation, BillRefKind, BillWiseConfig, Company,
    EntityKind, Features, GstClassification, GstRegistration, Ledger, LedgerLine,
    NatureOfTransaction, NegativeStockPolicy, PartyDetails, RegistrationType, ReservedGroup,
    StockItem, TaxDetails, TaxLedgerKind, Taxability, Unit, UnitKind, ValuationMethod, Voucher,
    VoucherMode, VoucherStatus,
};
use time::OffsetDateTime;
use time::macros::date;

const CASH: LedgerId = LedgerId(1);
const CAPITAL: LedgerId = LedgerId(2);
const BANK: LedgerId = LedgerId(3);
const BUYER: LedgerId = LedgerId(4);
const OTHER_BUYER: LedgerId = LedgerId(5);
const SALES: LedgerId = LedgerId(6);
const CGST: LedgerId = LedgerId(7);
const SGST: LedgerId = LedgerId(8);
const IGST: LedgerId = LedgerId(9);
const RENT: LedgerId = LedgerId(10);
const COIL: UnitId = UnitId(1);
const NOS: UnitId = UnitId(2);

fn gstin(first14: &str) -> Gstin {
    let check = gstin_check_character(first14).unwrap();
    Gstin::parse(&format!("{first14}{check}")).unwrap()
}

fn state(code: u8) -> StateCode {
    StateCode::new(code).unwrap()
}

fn group(kind: ReservedGroup) -> GroupId {
    reserved_groups()
        .into_iter()
        .find(|g| g.reserved == Some(kind))
        .unwrap()
        .id
}

fn ledger(id: LedgerId, name: &str, under: ReservedGroup) -> Ledger {
    Ledger {
        ineligible_itc: None,
        id,
        name: name.to_owned(),
        aliases: Vec::new(),
        group: Some(group(under)),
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
    }
}

fn buyer(id: LedgerId, name: &str, first14: &str, place: u8) -> Ledger {
    let mut l = ledger(id, name, ReservedGroup::SundryDebtors);
    l.party = Some(PartyDetails {
        registration: RegistrationType::Regular,
        gstin: Some(gstin(first14)),
        pan: None,
        state: Some(state(place)),
        address: Address::default(),
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    l
}

fn tax(id: LedgerId, name: &str, kind: TaxLedgerKind) -> Ledger {
    let mut l = ledger(id, name, ReservedGroup::DutiesAndTaxes);
    l.tax = Some(TaxDetails {
        kind,
        rate_percent: None,
    });
    l
}

fn line(ledger: LedgerId, amount: SignedAmount) -> LedgerLine {
    LedgerLine {
        rare: ledgerly_model::LineRare::new(),
        ledger,
        amount,
        bills: Vec::new().into(),
        cost: Vec::new().into(),
    }
}

fn dr(ledger: LedgerId, rupees: i64) -> LedgerLine {
    line(ledger, SignedAmount::dr(Paise::new(rupees * 100)))
}

/// `line` opening a new bill `name` for its whole amount, due `days` after the voucher date.
fn billed(mut line: LedgerLine, name: &str, days: u32) -> LedgerLine {
    line.bills = vec![BillAllocation {
        kind: BillRefKind::New,
        name: name.to_owned(),
        due_date: None,
        credit_days: Some(days),
        amount: line.amount,
    }]
    .into();
    line
}

fn cr(ledger: LedgerId, rupees: i64) -> LedgerLine {
    line(ledger, SignedAmount::cr(Paise::new(rupees * 100)))
}

fn type_of(kind: BaseVoucherKind) -> ledgerly_core::VoucherTypeId {
    default_voucher_types()
        .into_iter()
        .find(|t| t.base == kind)
        .unwrap()
        .id
}

fn voucher(id: u64, kind: BaseVoucherKind, on: Date, lines: Vec<LedgerLine>) -> Voucher {
    Voucher {
        id: VoucherId(id),
        type_id: type_of(kind),
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: on,
        status: VoucherStatus::Regular,
        mode: VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: Box::default(),
        ledger_lines: lines.into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    }
}

fn sale(id: u64, on: Date, party: LedgerId, place: u8, lines: Vec<LedgerLine>) -> Voucher {
    let mut v = voucher(id, BaseVoucherKind::Sales, on, lines);
    v.mode = VoucherMode::AccountingInvoice;
    v.party = Some(party);
    v.place_of_supply = Some(state(place));
    v
}

fn run(api: &mut Api, command: Command) {
    match api.execute(command) {
        Ok(ledgerly_core::Outcome::Value(_)) => {}
        other => panic!("setup command failed: {other:?}"),
    }
}

/// A simple unit.
fn unit(id: UnitId, symbol: &str, formal: &str) -> Unit {
    Unit {
        id,
        symbol: symbol.to_owned(),
        formal_name: formal.to_owned(),
        decimals: 0,
        kind: UnitKind::Simple,
        uqc: None,
        tally: None,
    }
}

/// A taxable stock item at `rate` percent from the start of the year, with no opening stock.
fn stock_item(id: u64, name: &str, unit: UnitId, rate: i64) -> StockItem {
    StockItem {
        ineligible_itc: None,
        id: StockItemId(id),
        name: name.to_owned(),
        aliases: Vec::new(),
        group: None,
        unit,
        alt_unit: None,
        hsn: None,
        gst_history: vec![ledgerly_model::GstHistory {
            effective_from: date!(2026 - 04 - 01),
            taxability: Taxability::Taxable,
            rate_percent: Some(Rate(Decimal::from(rate))),
        }],
        valuation: ValuationMethod::AverageCost,
        batches_enabled: false,
        track_mfg_date: false,
        use_expiry_dates: false,
        reverse_charge: false,
        opening: Vec::new(),
        standard_costs: Vec::new(),
        tally: None,
        prices: Vec::new(),
        standard_prices: Vec::new(),
        boms: Vec::new(),
    }
}

/// A fictional Maharashtra company registered for GST, named `name`.
fn maharashtra_company(
    name: &str,
    features: Features,
    negative_stock: NegativeStockPolicy,
) -> Company {
    Company {
        ineligible_itc_default: None,
        id: CompanyId(1),
        name: name.to_owned(),
        mailing_name: None,
        address: Address::default(),
        state: state(27),
        pan: None,
        registrations: vec![GstRegistration {
            gstin: gstin("27ABCDE1234F1Z"),
            state: state(27),
            effective_from: date!(2026 - 04 - 01),
            composition: false,
            type_changes: Vec::new(),
            address: None,
        }],
        fy_start: date!(2026 - 04 - 01),
        books_begin: date!(2026 - 04 - 01),
        entity_kind: EntityKind::Company,
        features,
        negative_stock,
        keyboard_preset: None,
    }
}

/// Creates `company` in `dir/file`, removing the file a last run left.
fn create_file(dir: &Path, file: &str, company: &Company) -> Api {
    let path = dir.join(file);
    let _removed = std::fs::remove_file(&path);
    Api::create(&path, company, Clock::Fixed(OffsetDateTime::UNIX_EPOCH)).unwrap()
}

/// The GST-only company of [`company_file`] and [`new_company_file`].
fn traders() -> Company {
    let features = Features {
        gst: true,
        ..Features::default()
    };
    maharashtra_company("Fictional Traders", features, NegativeStockPolicy::Block)
}

/// A company with nothing in it but what a new file starts with (mock `masters.empty`).
fn blank_company_file(dir: &Path) -> Api {
    blank_company_with(dir, &traders())
}

/// [`blank_company_file`] for a company that keeps inventory and has no stock item yet (mock
/// `masters.items-empty`: a company without inventory is not offered the Stock items tab).
fn blank_inventory_company_file(dir: &Path) -> Api {
    let company = Company {
        features: Features {
            inventory: true,
            ..traders().features
        },
        ..traders()
    };
    blank_company_with(dir, &company)
}

/// [`blank_company_file`] with books (and the first financial year) from 1 April 2025.
fn blank_2025_company_file(dir: &Path) -> Api {
    let company = Company {
        fy_start: date!(2025 - 04 - 01),
        books_begin: date!(2025 - 04 - 01),
        ..traders()
    };
    blank_company_with(dir, &company)
}

fn blank_company_with(dir: &Path, company: &Company) -> Api {
    // On the screens' clock (21 Nov 2026), not the epoch: an import forms its period from the
    // books' beginning to the end of the current financial year.
    let path = dir.join("snapshot-blank.ledgerly");
    let _removed = std::fs::remove_file(&path);
    Api::create(&path, company, sample_clock()).unwrap()
}

/// A loopback server that answers the import's requests the way a running other app would: a
/// small company (groups, three ledgers with opening balances, the Journal type and no vouchers).
/// It also answers the check against the other app (S23) with figures that agree with that
/// company. It runs for the life of the harness and returns the port it listens on, as text.
fn fake_import_server_port() -> &'static str {
    static PORT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PORT.get_or_init(|| fake_server(39417, "-10000.00"))
}

/// As [`fake_import_server_port`], with the other app's own figures for Cash at Dr 9,500 in both
/// its trial balance and its ledger closings (the mock's `import.checked`).
fn fake_differing_server_port() -> &'static str {
    static PORT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PORT.get_or_init(|| fake_server(39418, "-9500.00"))
}

/// Round s47: as [`fake_import_server_port`], holding the fourth voucher window for 3 seconds,
/// so the step-by-step read is captured half way (`import.wizard-pulling`, `-pull-cancelling`)
/// and a cancel then ends (`-pull-cancelled`).
fn fake_holding_server_port() -> &'static str {
    static PORT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PORT.get_or_init(|| fake_server_mode(39420, "-10000.00", FakeMode::HoldFourthWindow))
}

/// Round s47: as [`fake_import_server_port`], with a journal holding a stock line, which the
/// import refuses (`import.wizard-map-refused`; the refusal of
/// `w3_tally_import.rs::a_refusal_is_known_at_the_map_step_before_anything_is_written`).
fn fake_refused_server_port() -> &'static str {
    static PORT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PORT.get_or_init(|| fake_server_mode(39421, "-10000.00", FakeMode::StockVoucher))
}

/// Round s48: the folder `einvoice.exported` writes to, set by `main`.
static EINVOICE_OUT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Empties [`EINVOICE_OUT`], so each theme's `einvoice.exported` writes the same two files rather
/// than finding the last theme's there.
fn empty_einvoice_out(_: &mut ledgerly_app::AppCtx) {
    if let Some(folder) = EINVOICE_OUT.get() {
        let _ = std::fs::remove_dir_all(folder);
        let _ = std::fs::create_dir_all(folder);
    }
}

/// Round s47: a file exported from the other app (the import form, `TALLYMESSAGE` children) with
/// the fake app's company and one journal, written once into the temporary folder; its path.
fn fake_export_file_path() -> &'static str {
    static PATH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        // Under the capture's home folder, so the screen shows `~/Documents/...` as the mock does.
        let documents = std::path::Path::new(SETUP_HOME).join("Documents");
        let _ = std::fs::create_dir_all(&documents);
        let path = std::fs::canonicalize(&documents)
            .unwrap_or(documents)
            .join("godavari-transactions.xml");
        let text = "<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY>\
            <IMPORTDATA><REQUESTDATA><TALLYMESSAGE>\
            <GROUP NAME=\"Current Assets\"><GUID>g-ca</GUID><ALTERID>1</ALTERID><NAME>Current Assets</NAME></GROUP>\
            <GROUP NAME=\"Cash-in-Hand\"><GUID>g-cih</GUID><ALTERID>2</ALTERID><NAME>Cash-in-Hand</NAME><PARENT>Current Assets</PARENT></GROUP>\
            <LEDGER NAME=\"Cash\"><GUID>l-c</GUID><ALTERID>3</ALTERID><NAME>Cash</NAME><PARENT>Cash-in-Hand</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>\
            <LEDGER NAME=\"Capital\"><GUID>l-k</GUID><ALTERID>3</ALTERID><NAME>Capital</NAME><PARENT>Capital Account</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>\
            <VOUCHERTYPE NAME=\"Journal\"><GUID>vt-j</GUID><ALTERID>4</ALTERID><NAME>Journal</NAME></VOUCHERTYPE>\
            </TALLYMESSAGE><TALLYMESSAGE>\
            <VOUCHER VCHTYPE=\"Journal\" ACTION=\"Create\"><GUID>v-1</GUID><ALTERID>9</ALTERID><DATE>20260615</DATE>\
            <VOUCHERTYPENAME>Journal</VOUCHERTYPENAME><VOUCHERNUMBER>J-1</VOUCHERNUMBER>\
            <ALLLEDGERENTRIES.LIST><LEDGERNAME>Cash</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-500.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
            <ALLLEDGERENTRIES.LIST><LEDGERNAME>Capital</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>500.00</AMOUNT></ALLLEDGERENTRIES.LIST>\
            <ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL><ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>No</ISINVOICE></VOUCHER>\
            </TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>";
        std::fs::write(&path, text).unwrap();
        path.display().to_string()
    })
}

/// How a fake other app answers beyond its plain company.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FakeMode {
    Plain,
    HoldFourthWindow,
    StockVoucher,
}

/// One check row of the "Trial Balance" report as the help's sample-xml page writes it (read
/// 2026-11-28): the name, then the closing debit (negative) and credit, empty for nothing.
fn fake_tb_row(name: &str, debit: &str, credit: &str) -> String {
    format!(
        "<DSPACCNAME><DSPDISPNAME>{name}</DSPDISPNAME></DSPACCNAME><DSPACCINFO>\
         <DSPCLDRAMT><DSPCLDRAMTA>{debit}</DSPCLDRAMTA></DSPCLDRAMT>\
         <DSPCLCRAMT><DSPCLCRAMTA>{credit}</DSPCLCRAMTA></DSPCLCRAMT></DSPACCINFO>"
    )
}

/// The fake other app's answer to `request`, with `cash` as Cash's closing balance; `stock`
/// adds a journal with a stock line dated 10 April 2026 to the first voucher window.
fn fake_answer(request: &str, cash: &str, stock: bool) -> String {
    if request.contains("<ID>Trial Balance</ID>") {
        return format!(
            "<ENVELOPE>{}{}</ENVELOPE>",
            fake_tb_row("Current Assets", cash, ""),
            fake_tb_row("Capital Account", "", "10000.00")
        );
    }
    let closings = format!(
        "<LEDGER NAME=\"Cash\"><GUID>l-c</GUID><ALTERID>3</ALTERID><NAME>Cash</NAME><CLOSINGBALANCE>{cash}</CLOSINGBALANCE></LEDGER>\
         <LEDGER NAME=\"Rent\"><GUID>l-r</GUID><ALTERID>3</ALTERID><NAME>Rent</NAME><CLOSINGBALANCE></CLOSINGBALANCE></LEDGER>\
         <LEDGER NAME=\"Capital\"><GUID>l-k</GUID><ALTERID>3</ALTERID><NAME>Capital</NAME><CLOSINGBALANCE>10000.00</CLOSINGBALANCE></LEDGER>"
    );
    let inner = if request.contains("<ID>LedgerlyLedgerClosing</ID>") {
        closings.as_str()
    } else if request.contains("SVFROMDATE") {
        if stock && request.contains("<SVFROMDATE>20260401</SVFROMDATE>") {
            "<VOUCHER VCHTYPE=\"Journal\" ACTION=\"Create\"><GUID>v-stock</GUID>\
             <ALTERID>9</ALTERID><DATE>20260410</DATE>\
             <VOUCHERTYPENAME>Journal</VOUCHERTYPENAME><VOUCHERNUMBER>J-9</VOUCHERNUMBER>\
             <ALLINVENTORYENTRIES.LIST><STOCKITEMNAME>Widget</STOCKITEMNAME>\
             <ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>100.00</AMOUNT>\
             </ALLINVENTORYENTRIES.LIST><ISCANCELLED>No</ISCANCELLED><ISOPTIONAL>No</ISOPTIONAL>\
             <ISPOSTDATED>No</ISPOSTDATED><ISINVOICE>No</ISINVOICE></VOUCHER>"
        } else {
            ""
        }
    } else if request.contains("<ID>LedgerlyGroups</ID>") {
        "<GROUP NAME=\"Current Assets\"><GUID>g-ca</GUID><ALTERID>1</ALTERID><NAME>Current Assets</NAME></GROUP>\
         <GROUP NAME=\"Cash-in-Hand\"><GUID>g-cih</GUID><ALTERID>2</ALTERID><NAME>Cash-in-Hand</NAME><PARENT>Current Assets</PARENT></GROUP>"
    } else if request.contains("<ID>LedgerlyLedgers</ID>") {
        "<LEDGER NAME=\"Cash\"><GUID>l-c</GUID><ALTERID>3</ALTERID><NAME>Cash</NAME><PARENT>Cash-in-Hand</PARENT><OPENINGBALANCE>-10000.00</OPENINGBALANCE></LEDGER>\
         <LEDGER NAME=\"Rent\"><GUID>l-r</GUID><ALTERID>3</ALTERID><NAME>Rent</NAME><PARENT>Indirect Expenses</PARENT><OPENINGBALANCE>0</OPENINGBALANCE></LEDGER>\
         <LEDGER NAME=\"Capital\"><GUID>l-k</GUID><ALTERID>3</ALTERID><NAME>Capital</NAME><PARENT>Capital Account</PARENT><OPENINGBALANCE>10000.00</OPENINGBALANCE></LEDGER>"
    } else if request.contains("<ID>LedgerlyCompanies</ID>") {
        // Round s46: the list of companies the step-by-step import asks for.
        "<COMPANY NAME=\"Godavari Drip &amp; Pump Works\"><NAME TYPE=\"String\">Godavari Drip &amp; Pump Works</NAME></COMPANY>\
         <COMPANY NAME=\"Godavari Drip (old books)\"><NAME TYPE=\"String\">Godavari Drip (old books)</NAME></COMPANY>"
    } else if request.contains("<ID>LedgerlyVoucherTypes</ID>") {
        "<VOUCHERTYPE NAME=\"Journal\"><GUID>vt-j</GUID><ALTERID>4</ALTERID><NAME>Journal</NAME></VOUCHERTYPE>"
    } else {
        ""
    };
    format!(
        "<ENVELOPE><HEADER><VERSION>1</VERSION><STATUS>1</STATUS></HEADER><BODY><DATA><COLLECTION>{inner}</COLLECTION></DATA></BODY></ENVELOPE>"
    )
}

/// Starts the fake other app on `fixed` when it is free (so the capture is the same on every
/// run), else on any port; returns the port as text.
fn fake_server(fixed: u16, cash: &'static str) -> String {
    fake_server_mode(fixed, cash, FakeMode::Plain)
}

/// As [`fake_server`], answering as `mode` says.
fn fake_server_mode(fixed: u16, cash: &'static str, mode: FakeMode) -> String {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    let listener = TcpListener::bind(("127.0.0.1", fixed))
        .or_else(|_| TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut raw = Vec::new();
            let mut buf = [0_u8; 4096];
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&raw).into_owned();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let want = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if body.len() >= want {
                        break;
                    }
                }
            }
            let request = String::from_utf8_lossy(&raw).into_owned();
            // The fourth window of the books' period (1 Apr 2026 in windows of 31 days: 1 Apr,
            // 2 May, 2 Jun, 3 Jul) is held on every read.
            if mode == FakeMode::HoldFourthWindow
                && request.contains("<SVFROMDATE>20260703</SVFROMDATE>")
            {
                std::thread::sleep(std::time::Duration::from_secs(3));
            }
            let body = fake_answer(&request, cash, mode == FakeMode::StockVoucher);
            let reply = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _written = stream.write_all(reply.as_bytes());
        }
    });
    port
}

/// A fictional Maharashtra trader with a bank, two GST buyers and a few November vouchers.
fn company_file(dir: &Path) -> Api {
    let mut api = create_file(dir, "snapshot-company.ledgerly", &traders());
    create_masters(&mut api);
    post_november(&mut api);
    api
}

/// Fictional Traders' masters with no voucher: a company just set up (mock `home.empty`).
fn new_company_file(dir: &Path) -> Api {
    let mut api = create_file(dir, "snapshot-new.ledgerly", &traders());
    create_masters(&mut api);
    api
}

/// Sahyadri Hardware Stores (round s27): a Maharashtra company with inventory on and GST off, so
/// it has no GST registration; its masters are the mock's `PLAINCO` and `PLAIN_ITEMS`
/// (index.html): Asha Stores under Sundry Debtors, Mehta Wholesale under Sundry Creditors, the
/// Sales and Purchase ledgers, the unit nos, and the stock items Claw hammer and Steel padlock
/// 50 mm with no HSN and no GST rate. No voucher.
fn plain_traders_file(dir: &Path) -> Api {
    let mut company = maharashtra_company(
        "Sahyadri Hardware Stores",
        Features::default(),
        NegativeStockPolicy::Allow,
    );
    company.registrations = Vec::new();
    company.features = Features {
        inventory: true,
        gst: false,
        ..Features::default()
    };
    let mut api = create_file(dir, "snapshot-plain.ledgerly", &company);
    for l in [
        ledger(BUYER, "Asha Stores", ReservedGroup::SundryDebtors),
        ledger(
            OTHER_BUYER,
            "Mehta Wholesale",
            ReservedGroup::SundryCreditors,
        ),
        ledger(SALES, "Sales", ReservedGroup::SalesAccounts),
        ledger(RENT, "Purchase", ReservedGroup::PurchaseAccounts),
    ] {
        run(&mut api, Command::CreateLedger(l));
    }
    run(&mut api, Command::CreateUnit(unit(NOS, "nos", "Numbers")));
    for (id, name) in [(1, "Claw hammer"), (2, "Steel padlock 50 mm")] {
        let mut item = stock_item(id, name, NOS, 0);
        item.gst_history = Vec::new();
        run(&mut api, Command::CreateStockItem(item));
    }
    api
}

/// Which company file a shot opens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fixture {
    /// Godavari Drip & Pump Works, the sample company (`ledgerly-sample`): the company the mock
    /// shows on nearly every screen, so every shot that names no other company.
    Godavari,
    /// The sample company with one more sale on 19 Nov that takes the pickaxe 30 nos below zero,
    /// the situation of the mock's `balance-sheet.provisional` (index.html:1582, `pick: -30`).
    /// Capture-only: the sample's own books are untouched, and its company is made with the
    /// negative-stock policy Allow so the sale can post.
    GodavariShortStock,
    /// The sample company with a second godown, Store Room, and one purchase into it on 20 Nov
    /// (round s25): PB/0146, 12 sets of a new item "Drip kit, 1 acre" at 5,400.00, all to the
    /// Store Room ([`godavari_godowns_file`]). The mock's `sales-invoice.godown-allocation` and
    /// `godown-summary.*` (index.html `GODOWNS`, `GODOWN_KIT`).
    GodavariGodowns,
    /// The sample company with the stock item "Drip kit, 1 acre" kept in batches with the date of
    /// manufacturing (round s25), batches KIT-2610 (15 Oct 2026) and KIT-2611 (12 Nov 2026), and
    /// PB/0146 of 20 Nov: 12 sets at 5,400.00, 5 of KIT-2610 and 7 of KIT-2611
    /// ([`godavari_batches_file`]). The mock's `sales-invoice.batch-allocation` and
    /// `batch-summary.default` (index.html `BATCH_KIT`).
    GodavariBatches,
    /// [`Fixture::GodavariGodowns`] with two notes of 21 Nov (round s25,
    /// [`godavari_notes_file`]): delivery note DlvN/0001, 4 sets of the drip kit at 7,200.00 from
    /// the Store Room to Kisan Seva Kendra, and receipt note RN/0001, 6 sets at 5,400.00 into the
    /// Store Room from Rupa Polymers. The mock's `stock-note.rejection-*`,
    /// `stock-note.validation-error`, `bills-pending.*` and `sales-invoice.tracking`
    /// (index.html `STOCK_NOTE`).
    GodavariNotes,
    /// [`Fixture::GodavariGodowns`] with two orders of 18 Nov and a note against one (round s25,
    /// [`godavari_orders_file`]): sales order SO/0001 (Kisan Seva Kendra, 10 sets of the drip kit
    /// at 7,200.00, due 30 Nov), purchase order PO/0001 (Rupa Polymers, 8 sets at 5,400.00, due
    /// 28 Nov) and delivery note DlvN/0001 of 21 Nov, 4 sets from the Store Room against SO/0001.
    /// The mock's `order.validation-error`, `order-outstanding.*`, `stock-note.against-order`
    /// and `sales-invoice.against-order` (index.html `ORDER_OUT`).
    GodavariOrders,
    /// The sample company with price lists, standard selling prices and a party on a price level
    /// (round s25, [`godavari_prices_file`]): the Dealer and Retail lists from 1 Nov 2026 on the
    /// items of a new stock group "Pumps and sprayers", the nozzle set's standard selling prices
    /// and Kisan Seva Kendra on Dealer. The mock's `price-list.*`, `masters.party-price-level`,
    /// `masters.item-standard-price` and `sales-invoice.price-level` (index.html `PRICE_LIST`).
    GodavariPrices,
    /// [`Fixture::GodavariPrices`] with SI/0412 saved on the Dealer price level (round s25,
    /// [`godavari_priced_voucher_file`]). The mock's `balance-sheet.voucher-price-level`.
    GodavariPricedVoucher,
    /// [`Fixture::GodavariGodowns`] made a factory (round s25, [`godavari_factory_file`]): a unit
    /// kg, a stock item "Lateral offcut" (kg), a ledger "Manufacturing wages" and the drip kit's
    /// BOM Standard for 1 set: 2 rolls of lateral and 4 nozzle sets as components and 1 kg of
    /// offcut as scrap at 5%, all in the Main Location. The mock's `bom.*` and
    /// `stock-journal.manufacture*` (index.html `MFG_OFFCUT`).
    GodavariFactory,
    /// [`Fixture::GodavariFactory`] with four stock journals of 21 Nov (round s53,
    /// [`godavari_stock_alter_file`]): a transfer, a kit made with its lateral line on two
    /// godowns, and two manufacturing journals with scrap, the second with an additional cost.
    /// The mock's `stock-journal.alter-godowns`, `-alter-mfg` and `-alter-mfg-additional`.
    GodavariStockAlter,
    /// [`Fixture::GodavariStockAlter`] with the Store Room allocation of journal 2 saved at its
    /// own rate: the mock's `stock-journal.alter-alloc-rate`.
    GodavariStockAlterRate,
    /// The cost centres sample with the Projects category and PY/0319 allocated to both
    /// categories (round s53, [`godavari_cost_paid_file`]): the mock's
    /// `payment.alter-cost-categories`.
    GodavariCostPaid,
    /// The sample company with its API worker held ([`ApiWorker::hold`]): the books are given to
    /// the shell up front, so the title bar and the side rail are as in any shot, and every
    /// figure a screen asks the worker for stays "loading" for the whole shot. This is how
    /// `home.loading` and `balance-sheet.loading` are photographed; the hold is dropped before the
    /// next shot opens its company.
    GodavariHeld,
    /// The sample company with no 2B file imported and no IMS action or filing recorded
    /// ([`ledgerly_sample::create_without_2b`]): the mock's `recon-empty` and `recon-error`.
    GodavariNo2b,
    /// The sample company, in a folder of its own, whose backup folder holds one encrypted backup
    /// of it (round s32, [`godavari_encrypted_backup_file`]): the mock's
    /// `backup.restore-encrypted`. Capture-only: an encrypted company's backups are encrypted, and
    /// the restore pane asks for the secret by the backup, not by the open company.
    GodavariEncryptedBackup,
    /// The sample company, in a folder of its own, whose backup folder holds the mock's backups
    /// (round s49, [`godavari_scheduled_backups_file`]): a full scheduled backup, two scheduled
    /// backups of changes only and a manual backup, at the mock's times (`BK_ROWS`). The mock's
    /// `backup.default` and `backup.restore`.
    GodavariScheduledBackups,
    /// The sample company with the PIN code removed from Shree Ganesh Traders' address, the buyer
    /// of the mock's `sales-invoice.einvoice-not-ready` ("A registered buyer whose address has no
    /// PIN code"). Capture-only: the sample's own seed holds the PIN.
    GodavariBuyerNoPin,
    /// The sample company with its period lock moved back from 31 Oct to 1 Apr 2026, the day the
    /// books begin (round s32,
    /// [`godavari_early_lock_file`]), so April's reconciled RC/0208 can be altered and saved: the
    /// mock's `receipt.alter-reconciled`. Capture-only: the sample's own lock stays 31 Oct.
    GodavariEarlyLock,
    /// The sample company with an overseas buyer, Pacific Imports, under Sundry Debtors: the
    /// mock's `sales-invoice.export`.
    GodavariExport,
    /// [`Fixture::GodavariExport`] with a service, "Irrigation design consultancy, per day" (SAC
    /// 9983, 18 per cent, unit day): the mock's `sales-invoice.export-service` (round s67).
    GodavariExportService,
    /// The sample company with a UIN holder, Consulate of Fictia, Mumbai, and one sale to it
    /// (SI/0418 style: ten hand sprayers at 1,450.00 within Maharashtra, 25 Nov 2026): the mock's
    /// `gst.gstr1-uin` (round s74).
    GodavariUin,
    /// The sample company with a sales ledger whose nature of transaction is Deemed Exports
    /// Taxable: the mock's `masters.deemed-export-sales-ledger` (round s67).
    GodavariDeemed,
    /// The sample company with a transporter and a GTA freight ledger marked reverse charge: the
    /// mock's `purchase.reverse-charge`.
    GodavariRcm,
    /// [`Fixture::GodavariRcm`] with "HDPE pipe coil 32 mm" set "Applicable for Reverse Charge"
    /// and a freight ledger not set, "Transport charges": the mock's
    /// `purchase.reverse-charge-item` and `purchase.reverse-charge-f12-yes`.
    GodavariRcmMore,
    /// The sample company with a reverse-charge GTA purchase PB/0145 from Deccan Roadways, its
    /// payment, and an earlier purchase whose recipient's invoice was issued as RC/26-27/0001
    /// (round s71): the mock's `balance-sheet.voucher-rcm`, `-rcm-issue`, `-rcm-issued` and
    /// `-rcm-refused`.
    GodavariRcmDocuments,
    /// [`Fixture::GodavariRcmDocuments`] with PB/0145's invoice issued as RC/26-27/0002 and the
    /// purchase altered to 12,000.00 after it: the mock's `balance-sheet.voucher-rcm-altered`.
    GodavariRcmAltered,
    /// The sample company with its Journal type set to "Print voucher after saving", and its
    /// Payment type numbered by hand: the mock's `masters.voucher-type-alter` and
    /// `masters.voucher-type-manual`.
    GodavariPrintAfterSave,
    /// The sample company with its Journal type numbered Automatic (Manual Override) (round
    /// s38): the mock's `journal.manual-override`.
    GodavariJournalOverride,
    /// The sample company with its Journal type numbered Multi-user Auto (round s38): the
    /// mock's `journal.multi-user`.
    GodavariJournalMultiUser,
    /// The sample company with two godowns and its Journal, Sales, Stock Journal, Delivery Note
    /// and Physical Stock types numbered Automatic (Manual Override) (round s40): the mock's
    /// `*.manual-override` of the stock screens.
    GodavariGodownsOverride,
    /// As [`Fixture::GodavariGodownsOverride`], numbered Multi-user Auto: the mock's
    /// `*.multi-user` of the stock screens.
    GodavariGodownsMultiUser,
    /// The sample company filing its GST returns quarterly (QRMP, round s40): the mock's
    /// `gst.gstr1-quarterly`.
    GodavariQuarterly,
    /// The sample company on the standard desktop keys: the mock's `keys.standard-in-use`.
    GodavariStandardKeys,
    /// The sample company with a second Sales voucher type, "Cash Sales" (round s37): the mock's
    /// `voucher-type-pick.sales` and `voucher-type-pick.other`.
    GodavariTwoSalesTypes,
    /// The sample company with SI/0412's IRN recorded from the IRP response
    /// ([`sample_irn_response`]) and the invoice then re-dated 15 Nov, so its QR code no longer
    /// matches it: the mock's `balance-sheet.voucher-irn-mismatch`.
    GodavariIrnMismatch,
    /// The sample company with SI/0412's IRN and e-way bill recorded on 14 Nov and both cancelled
    /// that evening (the clock set to then for the cancellations): the mock's
    /// `balance-sheet.voucher-irn-cancelled`.
    GodavariIrnCancelled,
    /// The sample company with e-invoicing applicable from 1 Nov 2026 and SI/0412's IRN recorded
    /// from the IRP response ([`sample_irn_response`]): the mock's `einvoice.default` and
    /// `einvoice.settings` (index.html, the e-Invoice screen's comment).
    GodavariEInvoicing,
    /// [`Fixture::GodavariEInvoicing`] with SI/0417's IRN recorded by hand at 09:12 IST on the
    /// sample's today, within 24 hours of the capture clock, so it can be exported for the IRP's
    /// bulk cancellation (round s50): the mock's `einvoice.export-cancel` and
    /// `einvoice.exported-cancel`.
    GodavariEInvoicingCancel,
    /// The sample company with the assistant attached (later release): the fixed-answers test
    /// provider, never a real model, and one bill-photo draft stored as the bill reader would
    /// store it ([`godavari_assistant_file`]). Shown only on shots taken with [`Shot::ai_on`].
    GodavariAssistant,
    /// [`Fixture::GodavariAssistant`] with the tier set to this computer and the fixed-answers
    /// provider holding the two plain-words recordings of the mock's `quick-entry` states
    /// ([`godavari_words_file`]).
    GodavariWords,
    /// The sample company with the tier set to this computer and no provider attached, as in a
    /// build with no local model runtime: the mock's `quick-entry.not-installed`.
    GodavariNoModel,
    /// [`Fixture::GodavariAssistant`] with the tier set to this computer and the fixed-answers
    /// provider holding the text lines of the fixture bill photo `examples/fixtures/rupa-bill.png`
    /// ([`godavari_bill_file`]): the mock's `purchase-bill.*` states.
    GodavariBill,
    /// [`Fixture::GodavariBill`] with every line at the confidence of the `ocrs` reader, which
    /// gives none: each value needs review ([`godavari_bill_ocrs_file`]), the mock's
    /// `ai.purchase-bill.needs-review`.
    GodavariBillOcrs,
    /// [`Fixture::GodavariAssistant`] on the cloud tier, the Messages format, the capture's bill
    /// reader and a transport that never sends ([`godavari_cloud_bill_file`]): the mock's
    /// `ai.purchase-bill.cloud-*` states.
    GodavariCloudBill,
    /// [`Fixture::GodavariCloudBill`] with a transport that answers a 2B explanation with the
    /// mock's cause and sends nothing ([`godavari_explain_file`]): the mock's
    /// `ai.gst.recon-explain` states.
    GodavariExplain,
    /// The sample company with receipt RC/0219 moved to 14 Nov and the test provider naming it
    /// for the KSK INDORE line ([`godavari_bank_ai_file`]): the mock's `bank.ai-suggestions`.
    GodavariBankAi,
    /// The sample company with the mock's two saved bank rules ([`godavari_bank_rules_file`]):
    /// the mock's `bank.rules` and `bank.rule-voucher` (round s48).
    GodavariBankRules,
    /// The sample company with a second GSTIN (round s111).
    GodavariTwoGstins,
    /// The sample company with a payment that a line of its statement may stand for (round s111).
    GodavariInBooks,
    /// The sample company with Actual and Billed quantities on (round s111).
    GodavariBilled,
    /// [`s112::rows_file`].
    GodavariBillRows,
    /// [`s112::total_file`].
    GodavariBillTotal,
    /// [`s112::stranger_file`].
    GodavariBillStranger,
    /// [`s112::before_file`].
    GodavariBillBefore,
    /// [`s112::again_file`].
    GodavariBillAgain,
    /// [`Fixture::GodavariAssistant`] with the capture's OCR reader ready, as when both model
    /// files are there and load: the mock's `ai.ai-settings.local-ready`.
    GodavariOcrReady,
    /// [`Fixture::GodavariAssistant`] with the capture's model fetcher held, so a pressed
    /// download stays running for the photograph: the mock's `ai.ai-settings.local-downloading`.
    GodavariOcrHeld,
    /// Fictional Traders ([`company_file`]): the shots whose key paths or typed names need its
    /// data, or that show a state the sample does not have.
    Main,
    /// Fictional Traders' masters with no voucher yet ([`new_company_file`]).
    New,
    /// A company just created, with no master and no voucher ([`blank_company_file`]).
    Blank,
    /// [`Fixture::Blank`] with inventory on ([`blank_inventory_company_file`]).
    BlankInventory,
    /// [`Fixture::Blank`] with books from 1 April 2025, a year before the current one: the
    /// mock's `import.wizard-last-year` (round s67).
    Blank2025,
    /// Sahyadri Hardware Stores, a company with inventory and without GST (round s27,
    /// [`plain_traders_file`]): the mock's `sales-invoice.no-gst` and `purchase.no-gst`
    /// (index.html `PLAINCO`, `PLAIN_ITEMS`).
    PlainTraders,
    /// Sahyadri Agro Implements, the composition sample
    /// ([`ledgerly_sample::composition::create_composition`]): the mock's `gst.cmp08`.
    Composition,
    /// The composition sample with no category recorded: the mock's `gst.cmp08-no-category`.
    CompositionNoCategory,
    /// Indrayani Steel Fabricators, the TDS sample ([`ledgerly_sample::tds::create_tds`]): the
    /// mock's `tds.*` states and `journal.tds`.
    Tds,
    /// The TDS sample's masters with no TDS details recorded: the mock's `tds.not-enabled`.
    TdsNotEnabled,
    /// The TDS sample with Deccan Civil Contractors kept bill by bill, so a payment to them can
    /// take an Advance reference: the mock's `payment.advance-tds*` (round s111).
    TdsAdvance,
    /// The TDS sample with two September journals saved without a TDS working, as an import saves
    /// them: the button of `tds.return-imported` (round s111).
    TdsImported,
    /// [`Fixture::PayrollFiled`] with the deductor a Government office that deposits by book
    /// entry: the Form 24G labels of `payroll.salary-challan-book-entry` (round s111).
    PayrollBookEntry,
    /// The TDS sample registered for GST with TCS enabled
    /// ([`ledgerly_sample::tds::create_tds_with_tcs`]): the mock's `sales-invoice.tcs`.
    TdsTcs,
    /// The TCS variant of the TDS sample with the buyer Mula Scrap Traders in the United Arab
    /// Emirates: the mock's `tds.tcs-role-abroad`.
    TdsTcsAbroad,
    /// The TCS variant of the TDS sample with an Input CGST and an Input SGST beside its Output
    /// ones: the mock's `sales-invoice.tax-ledgers`, where each head asks for its ledger.
    TaxLedgers,
    /// The TDS sample with Deccan Civil Contractors outside India
    /// ([`ledgerly_sample::tds::create_tds_abroad`]): the mock's `journal.tds-abroad`.
    TdsAbroad,
    /// The TDS sample with a paid s.393(2) Sl. 17 row to a firm in the United Arab Emirates
    /// ([`ledgerly_sample::tds::create_tds_abroad_return`]): the mock's `tds.return-abroad`.
    TdsAbroadReturn,
    /// The TDS sample's company from 1 April 2025 with a paid Form 27Q row to the firm in the
    /// United Arab Emirates in January 2026 ([`ledgerly_sample::tds::create_tds_abroad_27q`]): the
    /// mock's `tds.statement-27q` (round s31).
    TdsAbroad27q,
    /// Krishna Valley Pump Assembly, the payroll sample
    /// ([`ledgerly_sample::payroll::create_payroll`]): the mock's `payroll.*` states.
    Payroll,
    /// The payroll sample with its salary tax paid month by month from April to September 2026
    /// ([`ledgerly_sample::payroll::create_payroll_filed`]): the mock's `payroll.income-tax`,
    /// `payroll.salary-tax-pay`, `payroll.salary-challan` and `payroll.form138*`.
    PayrollFiled,
    /// The payroll sample's company with no payroll settings recorded: the mock's
    /// `payroll.not-set`.
    PayrollNotSet,
    /// The payroll sample with F11 "Maintain Payroll" stored as No: the mock's
    /// `payroll.not-maintained`.
    PayrollOff,
    /// The payroll sample's masters-only company (no pay heads, no settings) with F11 "Enable
    /// Payroll Statutory" stored as No: the mock's `payroll.statutory-off`.
    PayrollStatutoryOff,
    /// The sample company with monthly filing recorded, so the unpaid bills name the return of
    /// each reversal: the mock's `gst.unpaid-bills`.
    GodavariMonthly,
    /// [`Fixture::GodavariMonthly`] with the bills KP/2231 and NST/1145 paid after their 180th
    /// days (round s72, [`godavari_paid_late_file`]): the mock's `gst.unpaid-bills-reavailed`.
    GodavariPaidLate,
    /// The sample company with the payment answers of November 2026 saved as the mock's form shows
    /// them (round s70): the mock's `gst.gstr3b-payment-answers`.
    GodavariPaymentAnswers,
    /// The sample company with cost centres on, Branches (Nashik, Pune) and Head Office in
    /// Primary Cost Category, and three journals allocated to them
    /// ([`ledgerly_sample::cost_centres::create_with_cost_centres`]): the mock's
    /// `cost-centres.*` and `payment.cost-centres`.
    GodavariCost,
    /// [`Fixture::GodavariCost`] with the Sales ledger taking cost centres (round s47): the mock's
    /// `sales-invoice.cost-centres`.
    GodavariSalesCost,
    /// [`Fixture::GodavariSalesCost`] with a second cost category, Projects, and its centre Ozar
    /// pump house (round s49): the mock's `sales-invoice.cost-category-pick`.
    GodavariSalesCostProjects,
    /// The sample company with the dollar, a Standard Rate of 84 on the sample's today, a Dollar
    /// Account and a bill of Gulf Agro Imports in dollars
    /// ([`ledgerly_sample::forex::create_with_forex`]): the mock's `forex.default`.
    GodavariForex,
    /// [`Fixture::GodavariForex`] with Gulf Agro Imports outside India and an export invoice in
    /// dollars saved on 20 Nov 2026 ([`godavari_forex_export_file`]): the mock's
    /// `sales-invoice.print-forex`.
    GodavariForexExport,
    /// [`Fixture::GodavariForex`] with the Journal voucher type's class "Forex Gain Or Loss" for
    /// forex gain/loss adjustments on Forex Gain/Loss and a Standard Rate of 84 on 21 Nov 2026
    /// ([`godavari_forex_class_file`]): the mock's `journal.forex-class*`.
    GodavariForexClass,
    /// The sample company with one cheque range, leaves 4501 to 4525 ("Book 1") on Saptagiri
    /// Commercial Bank A/c: the mock's `cheque-register.default` and `cheque-book.print-refused`.
    GodavariCheques,
    /// [`Fixture::GodavariCheques`] with the cheque layout of the CLI test (203 x 92 mm, an example,
    /// not a bank's format) stored for Saptagiri Commercial Bank A/c: the mock's `cheque-book.*`.
    GodavariChequeBook,
    /// The sample company with one budget, "Plan 2026-27" for 1 Apr 2026 to 31 Mar 2027: Rent and
    /// Salaries On Nett Transactions, Dr 3,00,000 and Dr 24,00,000. The mock's `budgets.*` and
    /// `budget-variance.default`.
    GodavariBudget,
    /// No company at all: the shell exactly as the app's `main` builds it
    /// (`Shell::cold_start`), with nothing opened. This is what a user sees on first launch.
    Cold,
    /// The cold start after a company was opened before: the Start screen with its list. The
    /// list is a real record of the sample company in a folder under the output folder; no
    /// company is opened and the user's config folder is never touched.
    ColdRecent,
    /// The sample company with security control on (S23): Meera the administrator, signed in;
    /// Ravi and Suresh (inactive) at Data Entry; Kavya at Auditor. The mock's `security.users`.
    GodavariSecured,
    /// [`Fixture::GodavariSecured`] signed in as Kavya, the Auditor: the mock's `home.auditor`.
    GodavariAuditor,
    /// The sample company opened from the recent list, which also holds a second company
    /// (a list entry only, never opened): the mock's `start.switch` (F3) and `ca.export`.
    GodavariRecent,
    /// The cold start whose recent list holds the sample company encrypted with the vault password
    /// `vault-pass` and with security control on: the gate states `security.unlock`, `recover`,
    /// `sign-in` and their refusals.
    ColdLocked,
    /// [`Fixture::GodavariSecured`] signed in as Ravi, Data Entry: the mock's
    /// `security.change-password`.
    GodavariRavi,
    /// [`Fixture::GodavariSecured`] with the level "No payments" of the mock's `security.level`.
    GodavariLevel,
    /// [`Fixture::GodavariSecured`] with the file encrypted (vault password `vault-pass`): the
    /// mock's `security.encrypted` and `security.vault-password`.
    GodavariEncrypted,
    /// The sample company with the saved template "Bank payments": the mock's
    /// `ca.sheet-delete-template`.
    GodavariTemplate,
    /// As [`Fixture::GodavariTemplate`], with an empty settings folder of its own, where a
    /// template is saved for all companies: the mock's `ca.sheet-all-companies` (round s32).
    GodavariTemplateShared,
    /// The sample company with the unit `pcs`, the stock groups Pipes and Kits and the saved
    /// templates "Bank payments" and "Opening stock": the mock's `ca.sheet-stock-items`.
    GodavariStock,
}

/// The fictional recovery key of the mock (`S23_KEY` in `design/mock-v2/index.html`).
const S23_KEY: &str =
    "a1b2-c3d4-e5f6-0718-293a-4b5c-6d7e-8f90-a1b2-c3d4-e5f6-0718-293a-4b5c-6d7e-8f90";

/// The users of the secured sample company, as the mock lists them: name, level, password,
/// active.
const S23_USERS: [(&str, &str, &str, bool); 3] = [
    ("Ravi", "Data Entry", "ravi-pass", true),
    ("Kavya", "Auditor", "kavya-pass", true),
    ("Suresh", "Data Entry", "suresh-pass", false),
];

/// The sample company and its file.
fn godavari_with_path(dir: &Path) -> (Api, std::path::PathBuf) {
    ledgerly_sample::create_under(dir, sample_clock()).unwrap()
}

/// The sample company with security control on and `who` signed in (see
/// [`Fixture::GodavariSecured`]).
fn godavari_secured_file(dir: &Path, who: (&str, &str)) -> Api {
    let mut api = godavari_company_file(dir);
    api.enable_security("Meera", &Password::new("meera-pass"))
        .unwrap();
    for (name, level, password, active) in S23_USERS {
        let id = api
            .create_user(name, level, &Password::new(password))
            .unwrap();
        if !active {
            api.alter_user(id, level, false).unwrap();
        }
    }
    if who.0 != "Meera" {
        api.sign_out();
        api.sign_in(who.0, &Password::new(who.1)).unwrap();
    }
    api
}

impl Fixture {
    /// Creates the company file in `dir` and opens it. Each call starts the file again. `None`
    /// for [`Fixture::Cold`], which opens nothing.
    fn open(self, dir: &Path) -> Option<Api> {
        match self {
            Fixture::Godavari | Fixture::GodavariHeld | Fixture::GodavariRecent => {
                Some(godavari_company_file(dir))
            }
            Fixture::GodavariNo2b => Some(godavari_no_2b_file(dir)),
            Fixture::GodavariEncryptedBackup => Some(godavari_encrypted_backup_file(dir)),
            Fixture::GodavariScheduledBackups => Some(godavari_scheduled_backups_file(dir)),
            Fixture::GodavariBuyerNoPin => Some(godavari_buyer_no_pin_file(dir)),
            Fixture::GodavariEarlyLock => Some(godavari_early_lock_file(dir)),
            Fixture::GodavariExport => Some(godavari_export_file(dir)),
            Fixture::GodavariExportService => Some(godavari_export_service_file(dir)),
            Fixture::GodavariUin => Some(godavari_uin_file(dir)),
            Fixture::GodavariDeemed => Some(godavari_deemed_file(dir)),
            Fixture::GodavariRcm => Some(godavari_rcm_file(dir)),
            Fixture::GodavariRcmDocuments => Some(godavari_rcm_documents_file(dir, false)),
            Fixture::GodavariRcmAltered => Some(godavari_rcm_documents_file(dir, true)),
            Fixture::GodavariRcmMore => Some(godavari_rcm_more_file(dir)),
            Fixture::GodavariPrintAfterSave => Some(godavari_print_after_save_file(dir)),
            Fixture::GodavariJournalOverride => Some(godavari_journal_method_file(
                dir,
                ledgerly_model::NumberingMethod::AutomaticManualOverride,
            )),
            Fixture::GodavariJournalMultiUser => Some(godavari_journal_method_file(
                dir,
                ledgerly_model::NumberingMethod::MultiUserAuto,
            )),
            Fixture::GodavariGodownsOverride => Some(numbered_by(
                godavari_godowns_file(dir),
                ledgerly_model::NumberingMethod::AutomaticManualOverride,
            )),
            Fixture::GodavariQuarterly => Some(godavari_quarterly_file(dir)),
            Fixture::GodavariGodownsMultiUser => Some(numbered_by(
                godavari_godowns_file(dir),
                ledgerly_model::NumberingMethod::MultiUserAuto,
            )),
            Fixture::GodavariStandardKeys => Some(godavari_standard_keys_file(dir)),
            Fixture::GodavariTwoSalesTypes => Some(godavari_two_sales_types_file(dir)),
            Fixture::GodavariIrnMismatch => Some(godavari_irn_file(dir, false)),
            Fixture::GodavariIrnCancelled => Some(godavari_irn_file(dir, true)),
            Fixture::GodavariEInvoicing => Some(godavari_einvoicing_file(dir)),
            Fixture::GodavariEInvoicingCancel => Some(godavari_einvoicing_cancel_file(dir)),
            Fixture::GodavariShortStock => Some(godavari_short_stock_file(dir)),
            Fixture::GodavariGodowns => Some(godavari_godowns_file(dir)),
            Fixture::GodavariFactory => Some(godavari_factory_file(dir)),
            Fixture::GodavariStockAlter => Some(godavari_stock_alter_file(dir, false)),
            Fixture::GodavariStockAlterRate => Some(godavari_stock_alter_file(dir, true)),
            Fixture::GodavariCostPaid => Some(godavari_cost_paid_file(dir)),
            Fixture::GodavariBatches => Some(godavari_batches_file(dir)),
            Fixture::GodavariNotes => Some(godavari_notes_file(dir)),
            Fixture::GodavariOrders => Some(godavari_orders_file(dir)),
            Fixture::GodavariPrices => Some(godavari_prices_file(dir)),
            Fixture::GodavariPricedVoucher => Some(godavari_priced_voucher_file(dir)),
            Fixture::GodavariAssistant => {
                Some(with_reader(godavari_assistant_file(dir), false, false))
            }
            Fixture::GodavariOcrReady => {
                Some(with_reader(godavari_assistant_file(dir), true, false))
            }
            Fixture::GodavariOcrHeld => {
                Some(with_reader(godavari_assistant_file(dir), false, true))
            }
            Fixture::GodavariWords => Some(godavari_words_file(dir)),
            Fixture::GodavariNoModel => Some(godavari_no_model_file(dir)),
            Fixture::GodavariBill => Some(godavari_bill_file(dir)),
            Fixture::GodavariBillOcrs => Some(godavari_bill_ocrs_file(dir)),
            Fixture::GodavariCloudBill => Some(godavari_cloud_bill_file(dir)),
            Fixture::GodavariExplain => Some(godavari_explain_file(dir)),
            Fixture::GodavariBankAi => Some(godavari_bank_ai_file(dir)),
            Fixture::GodavariBankRules => Some(godavari_bank_rules_file(dir)),
            Fixture::GodavariTwoGstins => Some(s111::two_gstins_file(dir)),
            Fixture::GodavariInBooks => Some(s111::in_books_file(dir)),
            Fixture::GodavariBilled => Some(s111::billed_file(dir)),
            Fixture::GodavariBillRows => Some(s112::rows_file(dir)),
            Fixture::GodavariBillTotal => Some(s112::total_file(dir)),
            Fixture::GodavariBillStranger => Some(s112::stranger_file(dir)),
            Fixture::GodavariBillBefore => Some(s112::before_file(dir)),
            Fixture::GodavariBillAgain => Some(s112::again_file(dir)),
            Fixture::Main => Some(company_file(dir)),
            Fixture::New => Some(new_company_file(dir)),
            Fixture::Blank => Some(blank_company_file(dir)),
            Fixture::BlankInventory => Some(blank_inventory_company_file(dir)),
            Fixture::Blank2025 => Some(blank_2025_company_file(dir)),
            Fixture::PlainTraders => Some(plain_traders_file(dir)),
            Fixture::GodavariSecured => Some(godavari_secured_file(dir, ("Meera", "meera-pass"))),
            Fixture::GodavariAuditor => Some(godavari_secured_file(dir, ("Kavya", "kavya-pass"))),
            Fixture::GodavariRavi => Some(godavari_secured_file(dir, ("Ravi", "ravi-pass"))),
            Fixture::GodavariLevel => Some(godavari_level_file(dir)),
            Fixture::GodavariEncrypted => {
                let mut api = godavari_secured_file(dir, ("Meera", "meera-pass"));
                drop(api.encrypt_company("vault-pass").unwrap());
                Some(api)
            }
            Fixture::GodavariTemplate | Fixture::GodavariTemplateShared => {
                Some(godavari_templates_file(dir, false))
            }
            Fixture::GodavariStock => Some(godavari_templates_file(dir, true)),
            Fixture::Composition => Some(composition_file(dir, true)),
            Fixture::CompositionNoCategory => Some(composition_file(dir, false)),
            Fixture::Tds => Some(tds_file(dir, true)),
            Fixture::TdsNotEnabled => Some(tds_file(dir, false)),
            Fixture::TdsAdvance => Some(s111_tds::tds_bill_wise_file(dir)),
            Fixture::TdsImported => Some(s111_tds::tds_imported_file(dir)),
            Fixture::PayrollBookEntry => Some(s111_tds::payroll_book_entry_file(dir)),
            Fixture::TdsAbroad => {
                let path = dir.join("snapshot-tds-abroad.ledgerly");
                let _removed = std::fs::remove_file(&path);
                Some(ledgerly_sample::tds::create_tds_abroad(&path, sample_clock()).unwrap())
            }
            Fixture::TdsAbroad27q => {
                let path = dir.join("snapshot-tds-abroad-27q.ledgerly");
                let _removed = std::fs::remove_file(&path);
                Some(ledgerly_sample::tds::create_tds_abroad_27q(&path, sample_clock()).unwrap())
            }
            Fixture::TdsAbroadReturn => {
                let path = dir.join("snapshot-tds-abroad-return.ledgerly");
                let _removed = std::fs::remove_file(&path);
                Some(ledgerly_sample::tds::create_tds_abroad_return(&path, sample_clock()).unwrap())
            }
            Fixture::TdsTcs => {
                let path = dir.join("snapshot-tds-tcs.ledgerly");
                let _removed = std::fs::remove_file(&path);
                Some(ledgerly_sample::tds::create_tds_with_tcs(&path, sample_clock()).unwrap())
            }
            Fixture::TdsTcsAbroad => {
                let path = dir.join("snapshot-tds-tcs-abroad.ledgerly");
                let _removed = std::fs::remove_file(&path);
                let mut api =
                    ledgerly_sample::tds::create_tds_with_tcs(&path, sample_clock()).unwrap();
                let ledgerly_core::Outcome::Value(books) = api.books().unwrap() else {
                    panic!("the sample's books are not readable");
                };
                let mut buyer = books
                    .masters
                    .ledgers
                    .values()
                    .find(|l| l.name == "Mula Scrap Traders")
                    .cloned()
                    .unwrap();
                "United Arab Emirates"
                    .clone_into(&mut buyer.party.as_mut().unwrap().address.country);
                run(&mut api, Command::AlterLedger(buyer));
                Some(api)
            }
            Fixture::TaxLedgers => {
                let path = dir.join("snapshot-tax-ledgers.ledgerly");
                let _removed = std::fs::remove_file(&path);
                let mut api =
                    ledgerly_sample::tds::create_tds_with_tcs(&path, sample_clock()).unwrap();
                let ledgerly_core::Outcome::Value(books) = api.books().unwrap() else {
                    panic!("the sample's books are not readable");
                };
                for (id, from, name) in [
                    (901, "Output CGST", "Input CGST"),
                    (902, "Output SGST", "Input SGST"),
                ] {
                    let mut ledger = books
                        .masters
                        .ledgers
                        .values()
                        .find(|l| l.name == from)
                        .cloned()
                        .unwrap();
                    ledger.id = ledgerly_core::LedgerId(id);
                    name.clone_into(&mut ledger.name);
                    run(&mut api, Command::CreateLedger(ledger));
                }
                Some(api)
            }
            Fixture::Payroll => Some(payroll_file(dir, true)),
            Fixture::PayrollFiled => Some(payroll_filed_file(dir)),
            Fixture::PayrollNotSet => Some(payroll_file(dir, false)),
            Fixture::PayrollOff => Some(payroll_features_file(dir, true, false, true)),
            Fixture::PayrollStatutoryOff => Some(payroll_features_file(dir, false, true, false)),
            Fixture::GodavariCost => {
                let path = dir.join("snapshot-cost-centres.ledgerly");
                let _removed = std::fs::remove_file(&path);
                Some(
                    ledgerly_sample::cost_centres::create_with_cost_centres(&path, sample_clock())
                        .unwrap(),
                )
            }
            Fixture::GodavariSalesCost | Fixture::GodavariSalesCostProjects => {
                let projects = self == Fixture::GodavariSalesCostProjects;
                let path = dir.join(if projects {
                    "snapshot-sales-cost-projects.ledgerly"
                } else {
                    "snapshot-sales-cost.ledgerly"
                });
                let _removed = std::fs::remove_file(&path);
                let mut api =
                    ledgerly_sample::cost_centres::create_with_cost_centres(&path, sample_clock())
                        .unwrap();
                let ledgerly_core::Outcome::Value(books) = api.books().unwrap() else {
                    panic!("the sample's books are not readable");
                };
                let mut sales = books
                    .masters
                    .ledgers
                    .values()
                    .find(|l| l.name == "Sales")
                    .cloned()
                    .unwrap();
                sales.cost_centres_applicable = true;
                run(&mut api, Command::AlterLedger(sales));
                if projects {
                    let category = ledgerly_core::CostCategoryId(902);
                    run(
                        &mut api,
                        Command::CreateCostCategory(ledgerly_model::CostCategory {
                            id: category,
                            name: "Projects".to_owned(),
                        }),
                    );
                    run(
                        &mut api,
                        Command::CreateCostCentre(ledgerly_model::CostCentre {
                            id: ledgerly_core::CostCentreId(912),
                            name: "Ozar pump house".to_owned(),
                            category,
                            parent: None,
                        }),
                    );
                }
                Some(api)
            }
            Fixture::GodavariForex => {
                let path = dir.join("snapshot-forex.ledgerly");
                let _removed = std::fs::remove_file(&path);
                Some(ledgerly_sample::forex::create_with_forex(&path, sample_clock()).unwrap())
            }
            Fixture::GodavariForexExport => Some(godavari_forex_export_file(dir)),
            Fixture::GodavariForexClass => Some(godavari_forex_class_file(dir)),
            Fixture::GodavariCheques => {
                let mut api = godavari_company_file(dir);
                let ledgerly_core::Outcome::Value(books) = api.books().unwrap() else {
                    panic!("the sample's books are not readable");
                };
                let bank = books
                    .masters
                    .ledgers
                    .values()
                    .find(|l| l.name == "Saptagiri Commercial Bank A/c")
                    .map(|l| l.id)
                    .unwrap();
                let range = ledgerly_api::ChequeRange::new(bank, 4501, 4525, "Book 1").unwrap();
                let added = api.add_cheque_range(range).unwrap();
                assert!(matches!(added, ledgerly_core::Outcome::Value(())));
                Some(api)
            }
            Fixture::GodavariChequeBook => {
                let mut api = godavari_company_file(dir);
                let ledgerly_core::Outcome::Value(books) = api.books().unwrap() else {
                    panic!("the sample's books are not readable");
                };
                let bank = books
                    .masters
                    .ledgers
                    .values()
                    .find(|l| l.name == "Saptagiri Commercial Bank A/c")
                    .map(|l| l.id)
                    .unwrap();
                let range = ledgerly_api::ChequeRange::new(bank, 4501, 4525, "Book 1").unwrap();
                let added = api.add_cheque_range(range).unwrap();
                assert!(matches!(added, ledgerly_core::Outcome::Value(())));
                let set = api.set_cheque_layout(bank, Some(CHEQUE_LAYOUT)).unwrap();
                assert!(matches!(set, ledgerly_core::Outcome::Value(())));
                Some(api)
            }
            Fixture::GodavariBudget => Some(godavari_budget(dir)),
            Fixture::GodavariPaymentAnswers => Some(godavari_payment_answers_file(dir)),
            Fixture::GodavariPaidLate => Some(godavari_paid_late_file(dir)),
            Fixture::GodavariMonthly => {
                let mut api = godavari_company_file(dir);
                let recorded = api
                    .set_gst_filing(ledgerly_api::GstFiling::Monthly)
                    .unwrap();
                assert!(matches!(recorded, ledgerly_core::Outcome::Value(())));
                Some(api)
            }
            Fixture::Cold | Fixture::ColdRecent | Fixture::ColdLocked => None,
        }
    }

    /// The shell this fixture starts with and the stage the harness continues at: a company's
    /// shell waits for its books ([`Stage::Warm`]); the cold start has none to wait for. The
    /// third value is the hold on the worker, for the fixture that keeps screens loading.
    fn shell(self, dir: &Path) -> (Shell, Stage, Option<Hold>) {
        match self.open(dir) {
            Some(api) => {
                let held_lock = api.lock_date();
                let held_books = match self {
                    Fixture::GodavariHeld => match api.books() {
                        Ok(ledgerly_core::Outcome::Value(books)) => Some(books.clone()),
                        other => panic!("no books to hand the shell: {other:?}"),
                    },
                    Fixture::Godavari
                    | Fixture::GodavariNo2b
                    | Fixture::GodavariEncryptedBackup
                    | Fixture::GodavariScheduledBackups
                    | Fixture::GodavariBuyerNoPin
                    | Fixture::GodavariEarlyLock
                    | Fixture::GodavariExport
                    | Fixture::GodavariExportService
                    | Fixture::GodavariUin
                    | Fixture::GodavariDeemed
                    | Fixture::GodavariRcm
                    | Fixture::GodavariRcmMore
                    | Fixture::GodavariRcmDocuments
                    | Fixture::GodavariRcmAltered
                    | Fixture::GodavariPrintAfterSave
                    | Fixture::GodavariJournalOverride
                    | Fixture::GodavariJournalMultiUser
                    | Fixture::GodavariGodownsOverride
                    | Fixture::GodavariGodownsMultiUser
                    | Fixture::GodavariQuarterly
                    | Fixture::GodavariStandardKeys
                    | Fixture::GodavariTwoSalesTypes
                    | Fixture::GodavariIrnMismatch
                    | Fixture::GodavariIrnCancelled
                    | Fixture::GodavariEInvoicing
                    | Fixture::GodavariEInvoicingCancel
                    | Fixture::GodavariShortStock
                    | Fixture::GodavariGodowns
                    | Fixture::GodavariFactory
                    | Fixture::GodavariStockAlter
                    | Fixture::GodavariStockAlterRate
                    | Fixture::GodavariCostPaid
                    | Fixture::GodavariBatches
                    | Fixture::GodavariNotes
                    | Fixture::GodavariOrders
                    | Fixture::GodavariPrices
                    | Fixture::GodavariPricedVoucher
                    | Fixture::GodavariAssistant
                    | Fixture::GodavariWords
                    | Fixture::GodavariNoModel
                    | Fixture::GodavariBill
                    | Fixture::GodavariBillOcrs
                    | Fixture::GodavariCloudBill
                    | Fixture::GodavariExplain
                    | Fixture::GodavariBankAi
                    | Fixture::GodavariBankRules
                    | Fixture::GodavariTwoGstins
                    | Fixture::GodavariInBooks
                    | Fixture::GodavariBilled
                    | Fixture::GodavariBillRows
                    | Fixture::GodavariBillTotal
                    | Fixture::GodavariBillStranger
                    | Fixture::GodavariBillBefore
                    | Fixture::GodavariBillAgain
                    | Fixture::GodavariOcrReady
                    | Fixture::GodavariOcrHeld
                    | Fixture::Main
                    | Fixture::New
                    | Fixture::Blank
                    | Fixture::BlankInventory
                    | Fixture::Blank2025
                    | Fixture::PlainTraders
                    | Fixture::GodavariSecured
                    | Fixture::GodavariAuditor
                    | Fixture::GodavariRecent
                    | Fixture::GodavariRavi
                    | Fixture::GodavariLevel
                    | Fixture::GodavariEncrypted
                    | Fixture::GodavariTemplate
                    | Fixture::GodavariTemplateShared
                    | Fixture::GodavariStock
                    | Fixture::Composition
                    | Fixture::CompositionNoCategory
                    | Fixture::Tds
                    | Fixture::TdsNotEnabled
                    | Fixture::TdsAdvance
                    | Fixture::TdsImported
                    | Fixture::PayrollBookEntry
                    | Fixture::TdsTcs
                    | Fixture::TdsTcsAbroad
                    | Fixture::TaxLedgers
                    | Fixture::TdsAbroad
                    | Fixture::TdsAbroadReturn
                    | Fixture::TdsAbroad27q
                    | Fixture::Payroll
                    | Fixture::PayrollFiled
                    | Fixture::PayrollNotSet
                    | Fixture::PayrollOff
                    | Fixture::PayrollStatutoryOff
                    | Fixture::GodavariMonthly
                    | Fixture::GodavariPaymentAnswers
                    | Fixture::GodavariPaidLate
                    | Fixture::GodavariCost
                    | Fixture::GodavariSalesCost
                    | Fixture::GodavariSalesCostProjects
                    | Fixture::GodavariForex
                    | Fixture::GodavariForexExport
                    | Fixture::GodavariForexClass
                    | Fixture::GodavariCheques
                    | Fixture::GodavariChequeBook
                    | Fixture::GodavariBudget
                    | Fixture::Cold
                    | Fixture::ColdRecent
                    | Fixture::ColdLocked => None,
                };
                let mut shell = Shell::new(Box::new(GatewayScreen::new()));
                let worker = ApiWorker::spawn(api).unwrap();
                let hold = held_books.map(|books| {
                    shell.app_ctx_mut().books = Some(books);
                    shell.app_ctx_mut().lock_date = held_lock;
                    worker.hold()
                });
                shell.app_ctx_mut().api = Some(worker);
                submit::note_changed();
                self.dress(&mut shell, dir);
                (shell, Stage::Warm, hold)
            }
            None if self == Fixture::ColdRecent => {
                let config = dir.join("recent-config");
                let _removed = std::fs::remove_dir_all(&config);
                let (api, path) = ledgerly_sample::create_under(dir, sample_clock()).unwrap();
                let entry = ledgerly_app::recent::describe(
                    &api,
                    &path,
                    ledgerly_core::Date::from_calendar_date(2026, time::Month::November, 21)
                        .unwrap(),
                )
                .expect("the sample's books are readable");
                drop(api);
                ledgerly_app::recent::record(&config, entry).unwrap();
                (
                    Shell::cold_start_with_recent(Some(config)),
                    Stage::Home,
                    None,
                )
            }
            None if self == Fixture::ColdLocked => {
                let config = dir.join("locked-config");
                let _removed = std::fs::remove_dir_all(&config);
                let (mut api, path) = godavari_with_path(dir);
                api.enable_security("Meera", &Password::new("meera-pass"))
                    .unwrap();
                api.create_user("Ravi", "Data Entry", &Password::new("ravi-pass"))
                    .unwrap();
                let entry = ledgerly_app::recent::describe(&api, &path, capture_today())
                    .expect("the sample's books are readable");
                drop(api.encrypt_company("vault-pass").unwrap());
                drop(api);
                ledgerly_app::recent::record(&config, entry).unwrap();
                (
                    Shell::cold_start_with_recent(Some(config)),
                    Stage::Home,
                    None,
                )
            }
            None => (Shell::cold_start(), Stage::Home, None),
        }
    }

    /// What a fixture adds to a company's shell: who is signed in, the recent list, or a
    /// prepared screen on top of Home (S23).
    fn dress(self, shell: &mut Shell, dir: &Path) {
        let signed = |name: &str, level: &str| ledgerly_app::SignedIn {
            name: name.to_owned(),
            level: level.to_owned(),
        };
        match self {
            Fixture::GodavariSecured | Fixture::GodavariLevel | Fixture::GodavariEncrypted => {
                shell.app_ctx_mut().signed_in = Some(signed("Meera", ledgerly_api::ADMINISTRATOR));
            }
            Fixture::GodavariRavi => {
                shell.app_ctx_mut().signed_in =
                    Some(signed("Ravi", ledgerly_api::security::DATA_ENTRY));
            }
            Fixture::GodavariAuditor => {
                shell.app_ctx_mut().signed_in =
                    Some(signed("Kavya", ledgerly_api::security::AUDITOR));
            }
            Fixture::GodavariTemplateShared => {
                let config = dir.join("templates-config");
                let _removed = std::fs::remove_dir_all(&config);
                shell.app_ctx_mut().recent_dir = Some(config);
            }
            Fixture::GodavariRecent => {
                let config = dir.join("switch-config");
                let _removed = std::fs::remove_dir_all(&config);
                switch_data_folder();
                let path = ledgerly_sample::path_under(dir);
                let api = Api::open(&path).unwrap();
                let entry = ledgerly_app::recent::describe(&api, &path, capture_today())
                    .expect("the sample's books are readable");
                drop(api);
                ledgerly_app::recent::record(&config, entry).unwrap();
                let ctx = shell.app_ctx_mut();
                ctx.recent_dir = Some(config);
                ctx.company_file = Some(path);
            }
            Fixture::Godavari
            | Fixture::GodavariIrnMismatch
            | Fixture::GodavariIrnCancelled
            | Fixture::GodavariEInvoicing
            | Fixture::GodavariEInvoicingCancel
            | Fixture::GodavariHeld
            | Fixture::GodavariNo2b
            | Fixture::GodavariEncryptedBackup
            | Fixture::GodavariScheduledBackups
            | Fixture::GodavariBuyerNoPin
            | Fixture::GodavariEarlyLock
            | Fixture::GodavariExport
            | Fixture::GodavariExportService
            | Fixture::GodavariUin
            | Fixture::GodavariDeemed
            | Fixture::GodavariRcm
            | Fixture::GodavariRcmMore
            | Fixture::GodavariRcmDocuments
            | Fixture::GodavariRcmAltered
            | Fixture::GodavariPrintAfterSave
            | Fixture::GodavariJournalOverride
            | Fixture::GodavariJournalMultiUser
            | Fixture::GodavariGodownsOverride
            | Fixture::GodavariGodownsMultiUser
            | Fixture::GodavariQuarterly
            | Fixture::GodavariStandardKeys
            | Fixture::GodavariTwoSalesTypes
            | Fixture::GodavariShortStock
            | Fixture::GodavariGodowns
            | Fixture::GodavariFactory
            | Fixture::GodavariStockAlter
            | Fixture::GodavariStockAlterRate
            | Fixture::GodavariCostPaid
            | Fixture::GodavariBatches
            | Fixture::GodavariNotes
            | Fixture::GodavariOrders
            | Fixture::GodavariPrices
            | Fixture::GodavariPricedVoucher
            | Fixture::GodavariAssistant
            | Fixture::GodavariWords
            | Fixture::GodavariNoModel
            | Fixture::GodavariBill
            | Fixture::GodavariBillOcrs
            | Fixture::GodavariCloudBill
            | Fixture::GodavariExplain
            | Fixture::GodavariBankAi
            | Fixture::GodavariBankRules
            | Fixture::GodavariTwoGstins
            | Fixture::GodavariInBooks
            | Fixture::GodavariBilled
            | Fixture::GodavariBillRows
            | Fixture::GodavariBillTotal
            | Fixture::GodavariBillStranger
            | Fixture::GodavariBillBefore
            | Fixture::GodavariBillAgain
            | Fixture::GodavariOcrReady
            | Fixture::GodavariOcrHeld
            | Fixture::Main
            | Fixture::New
            | Fixture::Blank
            | Fixture::BlankInventory
            | Fixture::Blank2025
            | Fixture::PlainTraders
            | Fixture::GodavariTemplate
            | Fixture::GodavariStock
            | Fixture::Composition
            | Fixture::CompositionNoCategory
            | Fixture::Tds
            | Fixture::TdsNotEnabled
            | Fixture::TdsAdvance
            | Fixture::TdsImported
            | Fixture::PayrollBookEntry
            | Fixture::TdsTcs
            | Fixture::TdsTcsAbroad
            | Fixture::TaxLedgers
            | Fixture::TdsAbroad
            | Fixture::TdsAbroadReturn
            | Fixture::TdsAbroad27q
            | Fixture::Payroll
            | Fixture::PayrollFiled
            | Fixture::PayrollNotSet
            | Fixture::PayrollOff
            | Fixture::PayrollStatutoryOff
            | Fixture::GodavariMonthly
            | Fixture::GodavariPaymentAnswers
            | Fixture::GodavariPaidLate
            | Fixture::GodavariCost
            | Fixture::GodavariSalesCost
            | Fixture::GodavariSalesCostProjects
            | Fixture::GodavariForex
            | Fixture::GodavariForexExport
            | Fixture::GodavariForexClass
            | Fixture::GodavariCheques
            | Fixture::GodavariChequeBook
            | Fixture::GodavariBudget
            | Fixture::Cold
            | Fixture::ColdRecent
            | Fixture::ColdLocked => {}
        }
    }
}

/// The data folder of the mock's `start.switch` under the capture's home folder: Kaveri Valley
/// Traders, never opened here, and `narmada-agro`, an encrypted file whose name is unknown until
/// it is unlocked. Both are made again on each call.
fn switch_data_folder() {
    assert!(
        ledgerly_app::paths::home_is_overridden(),
        "the capture's home folder is set before a file is written under ~"
    );
    let folder = ledgerly_app::recent::data_folder().unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let kaveri = Company {
        name: "Kaveri Valley Traders".to_owned(),
        state: state(29),
        registrations: Vec::new(),
        ..maharashtra_company("", Features::default(), NegativeStockPolicy::Block)
    };
    drop(create_file(
        &folder,
        "kaveri-valley-traders.ledgerly",
        &kaveri,
    ));
    let narmada = Company {
        name: "Narmada Agro Supplies".to_owned(),
        registrations: Vec::new(),
        ..maharashtra_company("", Features::default(), NegativeStockPolicy::Block)
    };
    let mut api = create_file(&folder, "narmada-agro.ledgerly", &narmada);
    drop(api.encrypt_company("narmada-pass").unwrap());
}

/// The sample company with security control on and the level "No payments" of the mock's
/// `security.level`: Owner's facilities, Payment vouchers and the Day Book disallowed, the Day
/// Book allowed for display and print.
fn godavari_level_file(dir: &Path) -> Api {
    use ledgerly_api::security::{Access, Facility, ReportFacility, Rule, SecurityLevel};
    let mut api = godavari_secured_file(dir, ("Meera", "meera-pass"));
    let payment = match api.books() {
        Ok(ledgerly_core::Outcome::Value(books)) => books
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == BaseVoucherKind::Payment)
            .map(|t| t.id)
            .expect("the sample has a Payment voucher type"),
        other => panic!("no books: {other:?}"),
    };
    let day_book = Facility::Report(ReportFacility::DayBook);
    api.save_security_level(&SecurityLevel {
        name: "No payments".to_owned(),
        base: Some(ledgerly_api::security::OWNER.to_owned()),
        disallow: vec![
            Rule {
                access: Access::FullAccess,
                facility: Facility::VoucherType(payment),
            },
            Rule {
                access: Access::FullAccess,
                facility: day_book,
            },
        ],
        allow: vec![Rule {
            access: Access::DisplayPrint,
            facility: day_book,
        }],
        back_dated_days: 0,
        cut_off: None,
    })
    .unwrap();
    api
}

/// The sample company with the mock's saved templates: "Bank payments" (the payments sheet of
/// `ca.sheet-import`) and, with `stock`, "Opening stock" (the Items worksheet of
/// `ca.sheet-stock-items`) with the unit and stock groups that sheet names.
fn godavari_templates_file(dir: &Path, stock: bool) -> Api {
    use ledgerly_api::{
        MappingTemplate, SheetColumn, SheetMapping, StockItemColumns, VoucherColumns,
    };
    let col = |l: &str| SheetColumn::Letter(l.to_owned());
    let mut api = godavari_company_file(dir);
    let payments = MappingTemplate {
        name: "Bank payments".to_owned(),
        sheet: None,
        header_row: 1,
        mapping: SheetMapping::Transactions(VoucherColumns {
            date: col("A"),
            voucher_type: col("B"),
            number: Some(col("C")),
            party: Some(col("D")),
            ledger: col("E"),
            amount: col("F"),
            side: col("G"),
            narration: Some(col("H")),
            bill_type: None,
            bill_name: None,
            transaction_type: None,
            inst_no: None,
            inst_date: None,
        }),
    };
    ok(api.save_mapping_template(&payments).unwrap());
    if stock {
        run(
            &mut api,
            Command::CreateUnit(Unit {
                id: UnitId(0),
                symbol: "pcs".to_owned(),
                formal_name: "Pieces".to_owned(),
                decimals: 0,
                kind: UnitKind::Simple,
                uqc: None,
                tally: None,
            }),
        );
        for name in ["Pipes", "Kits"] {
            run(
                &mut api,
                Command::CreateStockGroup(ledgerly_model::StockGroup {
                    id: ledgerly_core::StockGroupId(0),
                    name: name.to_owned(),
                    parent: None,
                    ineligible_itc: None,
                    tally: None,
                }),
            );
        }
        let opening = MappingTemplate {
            name: "Opening stock".to_owned(),
            sheet: Some("Items".to_owned()),
            header_row: 1,
            mapping: SheetMapping::StockItems(StockItemColumns {
                name: col("A"),
                under: Some(col("B")),
                unit: col("C"),
                opening_qty: Some(col("D")),
                opening_rate: Some(col("E")),
                godown: None,
                hsn: None,
                taxability: None,
                gst_rate: None,
                applicable_from: None,
                reverse_charge: None,
            }),
        };
        ok(api.save_mapping_template(&opening).unwrap());
    }
    api
}

/// The value of an outcome the fixture needs.
fn ok<T: std::fmt::Debug>(outcome: ledgerly_core::Outcome<T>) -> T {
    match outcome {
        ledgerly_core::Outcome::Value(v) => v,
        other @ ledgerly_core::Outcome::Unsupported(_) => {
            panic!("the fixture was refused: {other:?}")
        }
    }
}

/// The Users and security screen at the level "No payments" (mock `security.level`).
fn level_screen(_dir: &Path) -> Box<dyn ledgerly_app::Screen> {
    Box::new(ledgerly_app::screens::security::SecurityScreen::at(
        ledgerly_app::screens::security::SecurityForm::Level(Some("No payments".to_owned())),
    ))
}

/// The spreadsheet import screen at the mock's `ca.sheet-stock-items`: the template "Opening
/// stock" over a workbook whose first worksheet holds notes and whose Items worksheet lists
/// three items, the last with a unit the company does not have.
fn stock_sheet_screen(_dir: &Path) -> Box<dyn ledgerly_app::Screen> {
    assert!(
        ledgerly_app::paths::home_is_overridden(),
        "the capture's home folder is set before a file is written under ~"
    );
    let documents = ledgerly_app::paths::home().unwrap().join("Documents");
    std::fs::create_dir_all(&documents).unwrap();
    let mut wb = rust_xlsxwriter::Workbook::new();
    wb.add_worksheet()
        .set_name("Notes")
        .unwrap()
        .write_string(0, 0, "Opening stock, counted 31 March")
        .unwrap();
    let items = wb.add_worksheet().set_name("Items").unwrap();
    for (r, row) in [
        ["Name", "Group", "Unit", "Qty", "Rate"],
        ["1/2 inch lateral", "Pipes", "pcs", "100", "12.50"],
        ["Garden tap", "", "pcs", "", ""],
        ["Drip kit", "Kits", "box", "10", "450.00"],
    ]
    .iter()
    .enumerate()
    {
        for (c, text) in row.iter().enumerate() {
            items
                .write_string(u32::try_from(r).unwrap(), u16::try_from(c).unwrap(), *text)
                .unwrap();
        }
    }
    wb.save(documents.join("opening-stock.xlsx")).unwrap();
    let mut screen = ledgerly_app::screens::ca::SheetImportScreen::default();
    screen.fill(
        ledgerly_app::screens::ca::SheetKind::StockItems,
        "Opening stock",
        "~/Documents/opening-stock.xlsx",
        &["A", "B", "C", "D", "E", ""],
    );
    screen.set_worksheet("Items");
    Box::new(screen)
}

/// The Users and security screen showing the mock's fixed recovery key (`security.recovery-key`).
fn recovery_key_screen(_dir: &Path) -> Box<dyn ledgerly_app::Screen> {
    Box::new(ledgerly_app::screens::security::SecurityScreen::showing_sample_key(S23_KEY))
}

/// The spreadsheet import screen filled as the mock's `ca.sheet-import` shows it, over a payments
/// sheet written into `dir`.
fn sheet_import_screen(_dir: &Path) -> Box<dyn ledgerly_app::Screen> {
    assert!(
        ledgerly_app::paths::home_is_overridden(),
        "the capture's home folder is set before a file is written under ~"
    );
    let documents = ledgerly_app::paths::home().unwrap().join("Documents");
    std::fs::create_dir_all(&documents).unwrap();
    let sheet = documents.join("may-payments.csv");
    std::fs::write(
        &sheet,
        "Date,Voucher type,Voucher number,Party,Ledger,Amount,Dr or Cr,Narration\n\
         01-05-2026,Payment,,,Rent,\"25,000.00\",Dr,\n\
         ,,,,Cash,\"25,000.00\",Cr,\n\
         02-05-2026,Payment,,,Electricity,\"4,10.5\",Dr,\n",
    )
    .unwrap();
    let mut screen = ledgerly_app::screens::ca::SheetImportScreen::default();
    screen.fill(
        ledgerly_app::screens::ca::SheetKind::Transactions,
        "Bank payments",
        "~/Documents/may-payments.csv",
        &["A", "B", "C", "D", "E", "F", "G", "H"],
    );
    Box::new(screen)
}

/// The payments mapping under the name "Monthly payments" (mock `ca.sheet-all-companies`).
fn sheet_all_companies_screen(dir: &Path) -> Box<dyn ledgerly_app::Screen> {
    // The sheet file of `ca.sheet-import` is written by its own screen maker; only the form's
    // template name differs.
    let _payments_sheet_written = sheet_import_screen(dir);
    let mut sheet = ledgerly_app::screens::ca::SheetImportScreen::default();
    sheet.fill(
        ledgerly_app::screens::ca::SheetKind::Transactions,
        "Monthly payments",
        "~/Documents/may-payments.csv",
        &["A", "B", "C", "D", "E", "F", "G", "H"],
    );
    Box::new(sheet)
}

/// Puts `screen` on top of the active tab.
fn push(shell: &mut Shell, screen: Box<dyn ledgerly_app::Screen>) {
    shell.tabs_mut().active_stack_mut().unwrap().push(screen);
}

/// The capture's today: 21 Nov 2026, the sample's own date.
fn capture_today() -> ledgerly_core::Date {
    ledgerly_core::Date::from_calendar_date(2026, time::Month::November, 21).unwrap()
}

/// The sample company, posted from its seed through the API in `dir`. Its clock is the sample's
/// own "today" (21 Nov 2026, noon IST), so audit stamps and dates agree with the mock.
/// The company of [`Fixture::GodavariBudget`].
fn godavari_budget(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let ledgerly_core::Outcome::Value(books) = api.books().unwrap() else {
        panic!("the sample's books are not readable");
    };
    let ledger = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == name)
            .map(|l| l.id)
            .unwrap()
    };
    let year = ledgerly_core::Period::new(
        time::macros::date!(2026 - 04 - 01),
        time::macros::date!(2027 - 03 - 31),
    )
    .unwrap();
    let added = api.add_budget("Plan 2026-27", None, year).unwrap();
    assert!(matches!(added, ledgerly_core::Outcome::Value(())));
    for (name, rupees) in [("Rent", 300_000), ("Salaries", 2_400_000)] {
        let line = ledgerly_api::BudgetLine {
            target: ledgerly_api::BudgetTarget::Ledger {
                ledger: ledger(name),
                basis: ledgerly_api::BudgetBasis::NettTransactions,
            },
            amount: ledgerly_core::SignedAmount::dr(ledgerly_core::Paise::new(rupees * 100)),
        };
        let set = api.set_budget_line("Plan 2026-27", line).unwrap();
        assert!(matches!(set, ledgerly_core::Outcome::Value(())));
    }
    api
}

/// The cheque layout of [`Fixture::GodavariChequeBook`]: the CLI test's (`s25_cli_cheques.rs`).
const CHEQUE_LAYOUT: &str = "width_mm = 203\nheight_mm = 92\ndate = { x_mm = 160, y_mm = 10, width_mm = 40 }\npayee = { x_mm = 20, y_mm = 25, width_mm = 150 }\namount_words = { x_mm = 20, y_mm = 40, width_mm = 120 }\namount_figures = { x_mm = 160, y_mm = 40, width_mm = 40 }\n";

fn godavari_company_file(dir: &Path) -> Api {
    let (api, _path) = ledgerly_sample::create_under(dir, sample_clock()).unwrap();
    api
}

/// The sample company with Pacific Imports, a buyer outside India (registration Overseas, no
/// GSTIN and no state; a street line, a place and the country, United States of America, whose
/// code US the e-invoice needs), under Sundry Debtors, and the sales ledger Export sales (LUT/Bond), whose nature of transaction
/// is Exports – LUT/Bond (taxable at the sample Sales ledger's 18 per cent), at the next free
/// ledger ids.
/// The sample company with "Sales to EOU (deemed export)", a sales ledger taxable at 18 per cent
/// whose nature of transaction is Deemed Exports Taxable (round s67).
fn godavari_deemed_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let next = books.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let mut deemed = ledger(
        LedgerId(next),
        "Sales to EOU (deemed export)",
        ReservedGroup::SalesAccounts,
    );
    deemed.gst = Some(GstClassification {
        hsn: None,
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
        nature: Some(NatureOfTransaction::DeemedExportsTaxable),
        reverse_charge: false,
    });
    match api.execute(ledgerly_api::Command::CreateLedger(deemed)) {
        Ok(ledgerly_core::Outcome::Value(_)) => {}
        other => panic!("the ledger was not created: {other:?}"),
    }
    api
}

fn godavari_export_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let next = books.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let mut pacific = ledger(
        LedgerId(next),
        "Pacific Imports",
        ReservedGroup::SundryDebtors,
    );
    pacific.party = Some(PartyDetails {
        registration: RegistrationType::Overseas,
        gstin: None,
        pan: None,
        state: None,
        address: Address {
            lines: vec!["200 Market Street".to_owned(), "San Francisco".to_owned()],
            country: "United States of America".to_owned(),
            ..Address::default()
        },
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    let mut export_sales = ledger(
        LedgerId(next + 1),
        "Export sales (LUT/Bond)",
        ReservedGroup::SalesAccounts,
    );
    export_sales.gst = Some(GstClassification {
        hsn: None,
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
        nature: Some(NatureOfTransaction::ExportsLutBond),
        reverse_charge: false,
    });
    for l in [pacific, export_sales] {
        match api.execute(ledgerly_api::Command::CreateLedger(l)) {
            Ok(ledgerly_core::Outcome::Value(_)) => {}
            other => panic!("the ledger was not created: {other:?}"),
        }
    }
    api
}

/// The sample company with a UIN holder, "Consulate of Fictia, Mumbai" (a made-up UIN in GSTN's
/// `22YYAAA99999UN*` (see `ledgerly_core::Uin`) layout, state 27), and ten "Hand sprayer 16 L" at 1,450.00 sold to it on
/// 25 Nov 2026 through the item invoice screen's own draft and the API's tax computation, as
/// [`godavari_forex_export_file`] saves its invoice. The mock's `gst.gstr1-uin` (round s74).
fn godavari_uin_file(dir: &Path) -> Api {
    use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
    let mut api = godavari_company_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let next = books.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let mut mission = ledger(
        LedgerId(next),
        "Consulate of Fictia, Mumbai",
        ReservedGroup::SundryDebtors,
    );
    mission.party = Some(PartyDetails {
        registration: RegistrationType::Uin,
        gstin: None,
        pan: None,
        state: Some(state(27)),
        address: Address {
            lines: vec!["Bandra Kurla Complex".to_owned()],
            pincode: Some("400051".to_owned()),
            state: Some(state(27)),
            country: String::new(),
        },
        price_level: None,
        uin: ledgerly_core::Uin::parse("2724XYZ00123UN2").ok(),
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    run(&mut api, Command::CreateLedger(mission));
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let fy = ledgerly_core::FinancialYear::april(2026).unwrap();
    let sales = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales && t.active)
        .map(|t| t.id)
        .unwrap();
    let ledgerly_core::Outcome::Value(mut screen) =
        ItemInvoiceScreen::open(&books, sales, fy, date!(2026 - 11 - 25)).unwrap()
    else {
        panic!("the sales type is entered on the item invoice screen");
    };
    let m = &books.masters;
    screen.set_party_text("Consulate of Fictia");
    screen.submit(m);
    "27".clone_into(&mut screen.draft_mut().place_text);
    screen.submit(m);
    screen.set_account_text("sales");
    screen.submit(m);
    screen.submit(m);
    screen.set_item_text(0, "Hand sprayer 16 L");
    screen.submit(m);
    "10".clone_into(&mut screen.draft_mut().rows[0].qty_text);
    screen.submit(m);
    "1450".clone_into(&mut screen.draft_mut().rows[0].rate_text);
    screen.submit(m);
    let mut voucher = screen.draft().build_voucher(m, fy).unwrap();
    let bills = screen.draft().party_bills(m).unwrap();
    let gst = match api.invoice_gst_with_bills(&voucher, &bills) {
        Ok(ledgerly_core::Outcome::Value(gst)) => gst,
        other => panic!("the UIN holder's invoice tax was not computed: {other:?}"),
    };
    voucher.ledger_lines = gst.ledger_lines.into();
    voucher.gst = Some(Box::new(gst.stored));
    run(&mut api, Command::PostVoucher(voucher));
    api
}

/// [`godavari_export_file`] with the mock's export-service item: "Irrigation design consultancy,
/// per day", SAC 9983, taxable at 18 per cent, in a new unit "day" (UQC OTH), at the next free
/// ids.
fn godavari_export_service_file(dir: &Path) -> Api {
    let mut api = godavari_export_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let unit_id = UnitId(books.masters.units.keys().map(|id| id.0).max().unwrap_or(0) + 1);
    let item_id = books
        .masters
        .stock_items
        .keys()
        .map(|id| id.0)
        .max()
        .unwrap_or(0)
        + 1;
    // UQC OTH (others) so the e-invoice cell is ready, as the mock draws it.
    let mut day = unit(unit_id, "day", "Days");
    day.uqc = Some("OTH".to_owned());
    run(&mut api, Command::CreateUnit(day));
    let mut item = stock_item(
        item_id,
        "Irrigation design consultancy, per day",
        unit_id,
        18,
    );
    item.hsn = Some(ledgerly_core::Hsn::parse("9983").unwrap());
    run(&mut api, Command::CreateStockItem(item));
    api
}

/// The forex sample ([`ledgerly_sample::forex::create_with_forex`]) with Gulf Agro Imports made a
/// buyer outside India (registration Overseas; Dubai, United Arab Emirates), the sales ledger
/// Export sales (LUT/Bond) of [`godavari_export_file`], and an export invoice saved through the
/// item invoice screen's own draft and the API's tax computation: on 20 Nov 2026, ten "PVC ball
/// valve 50 mm" at `$10 @ 82` to Gulf Agro Imports. The mock's `sales-invoice.print-forex`.
/// The forex sample with the Journal voucher type's class for forex gain/loss adjustments
/// ("Forex Gain Or Loss", the help's example, on Forex Gain/Loss) and a Standard Rate of 84 on
/// 21 Nov 2026, the day the journal is entered: the mock's `journal.forex-class*`.
fn godavari_forex_class_file(dir: &Path) -> Api {
    let path = dir.join("snapshot-forex-class.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let mut api = ledgerly_sample::forex::create_with_forex(&path, sample_clock()).unwrap();
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let usd = *books.masters.currencies.keys().next().unwrap();
    let journal = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == ledgerly_model::BaseVoucherKind::Journal && t.active)
        .unwrap()
        .id;
    let forex = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == ledgerly_sample::forex::FOREX_LEDGER)
        .unwrap()
        .id;
    for command in [
        Command::Currency(ledgerly_api::CurrencyCommand::SetRates {
            date: date!(2026 - 11 - 21),
            rates: vec![ledgerly_api::DatedRates {
                currency: usd,
                standard: Some(Rate(Decimal::from(84))),
                selling: None,
                buying: None,
                tt_buying: None,
            }],
        }),
        Command::Currency(ledgerly_api::CurrencyCommand::SetVoucherClasses {
            voucher_type: journal,
            classes: vec![ledgerly_model::VoucherClass {
                name: "Forex Gain Or Loss".to_owned(),
                forex_gain_loss: Some(forex),
            }],
        }),
    ] {
        match api.execute(command) {
            Ok(ledgerly_core::Outcome::Value(_)) => {}
            other => panic!("the forex class fixture was not made: {other:?}"),
        }
    }
    api
}

fn godavari_forex_export_file(dir: &Path) -> Api {
    use ledgerly_app::screens::item_invoice::ItemInvoiceScreen;
    let path = dir.join("snapshot-forex-export.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let mut api = ledgerly_sample::forex::create_with_forex(&path, sample_clock()).unwrap();
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let mut gulf = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == ledgerly_sample::forex::PARTY)
        .cloned()
        .unwrap();
    gulf.party = Some(PartyDetails {
        registration: RegistrationType::Overseas,
        gstin: None,
        pan: None,
        state: None,
        address: Address {
            lines: vec!["Dubai".to_owned()],
            country: "United Arab Emirates".to_owned(),
            ..Address::default()
        },
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    match api.execute(Command::AlterLedger(gulf)) {
        Ok(ledgerly_core::Outcome::Value(_)) => {}
        other => panic!("the party was not altered: {other:?}"),
    }
    let next = books.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let mut export_sales = ledger(
        LedgerId(next),
        "Export sales (LUT/Bond)",
        ReservedGroup::SalesAccounts,
    );
    export_sales.gst = Some(GstClassification {
        hsn: None,
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
        nature: Some(NatureOfTransaction::ExportsLutBond),
        reverse_charge: false,
    });
    match api.execute(Command::CreateLedger(export_sales)) {
        Ok(ledgerly_core::Outcome::Value(_)) => {}
        other => panic!("the ledger was not created: {other:?}"),
    }
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let fy = ledgerly_core::FinancialYear::april(2026).unwrap();
    let sales = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == BaseVoucherKind::Sales && t.active)
        .map(|t| t.id)
        .unwrap();
    let ledgerly_core::Outcome::Value(mut screen) =
        ItemInvoiceScreen::open(&books, sales, fy, date!(2026 - 11 - 20)).unwrap()
    else {
        panic!("the sales type is entered on the item invoice screen");
    };
    let m = &books.masters;
    screen.set_party_text(ledgerly_sample::forex::PARTY);
    screen.submit(m);
    screen.set_account_text("Export sales (LUT/Bond)");
    screen.submit(m);
    screen.submit(m);
    "4411207".clone_into(&mut screen.draft_mut().export.shipping_bill_no);
    screen.submit(m);
    "18-11-2026".clone_into(&mut screen.draft_mut().export.shipping_bill_date_text);
    screen.submit(m);
    "INNSA1".clone_into(&mut screen.draft_mut().export.port_code);
    screen.submit(m);
    // round s67: the service place of supply, left blank for goods
    screen.submit(m);
    screen.set_item_text(0, "PVC ball valve 50 mm");
    screen.submit(m);
    "10".clone_into(&mut screen.draft_mut().rows[0].qty_text);
    screen.submit(m);
    "$10 @ 82".clone_into(&mut screen.draft_mut().rows[0].rate_text);
    screen.submit(m);
    let mut voucher = screen.draft().build_voucher(m, fy).unwrap();
    let bills = screen.draft().party_bills(m).unwrap();
    let gst = match api.invoice_gst_with_bills(&voucher, &bills) {
        Ok(ledgerly_core::Outcome::Value(gst)) => gst,
        other => panic!("the export invoice's tax was not computed: {other:?}"),
    };
    // As the screen saves it (`with_engine_lines`): the engine's lines and their foreign amounts
    // beside the stock lines' own.
    voucher.ledger_lines = gst.ledger_lines.into();
    voucher
        .rare
        .forex
        .retain(|f| matches!(f.target, ledgerly_model::ForexTarget::Item(_)));
    voucher.rare.forex.extend(gst.forex);
    voucher.gst = Some(Box::new(gst.stored));
    match api.execute(Command::PostVoucher(voucher)) {
        Ok(ledgerly_core::Outcome::Value(_)) => {}
        other => panic!("the export invoice was not saved: {other:?}"),
    }
    api
}

/// The sample company with an unregistered transporter in Maharashtra, Deccan Roadways, and the
/// service ledger "GTA freight" (SAC 996791 at 5%) with "Applicable for Reverse Charge" set: the
/// mock's `purchase.reverse-charge` and `masters.rcm-service-ledger`.
/// The sample company with its Journal type's "Print voucher after saving" on (round s35).
fn godavari_print_after_save_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let mut journal = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == ledgerly_model::BaseVoucherKind::Journal)
            .unwrap()
            .clone(),
        other => panic!("no books: {other:?}"),
    };
    journal.print_after_save = true;
    match api.execute(ledgerly_api::Command::AlterVoucherType(journal)) {
        Ok(ledgerly_core::Outcome::Value(_)) => {}
        other => panic!("the journal type was not altered: {other:?}"),
    }
    let mut payment = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == ledgerly_model::BaseVoucherKind::Payment)
            .unwrap()
            .clone(),
        other => panic!("no books: {other:?}"),
    };
    payment.numbering.method = ledgerly_model::NumberingMethod::Manual;
    match api.execute(ledgerly_api::Command::AlterVoucherType(payment)) {
        Ok(ledgerly_core::Outcome::Value(_)) => api,
        other => panic!("the payment type was not altered: {other:?}"),
    }
}

/// The sample company with its Journal type numbered by `method` (round s38).
fn godavari_journal_method_file(dir: &Path, method: ledgerly_model::NumberingMethod) -> Api {
    numbered_by(godavari_company_file(dir), method)
}

/// The sample company filing its GST returns quarterly (round s40).
fn godavari_quarterly_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    match api.set_gst_filing(ledgerly_api::GstFiling::Quarterly) {
        Ok(ledgerly_core::Outcome::Value(())) => api,
        other => panic!("the filing frequency was not stored: {other:?}"),
    }
}

/// `api`'s Journal, Sales, Stock Journal, Delivery Note and Physical Stock types numbered by
/// `method` (rounds s38 and s40).
fn numbered_by(mut api: Api, method: ledgerly_model::NumberingMethod) -> Api {
    use ledgerly_model::BaseVoucherKind as K;
    let types: Vec<ledgerly_model::VoucherType> = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b
            .masters
            .voucher_types
            .values()
            .filter(|t| {
                [
                    K::Journal,
                    K::Sales,
                    K::StockJournal,
                    K::DeliveryNote,
                    K::PhysicalStock,
                ]
                .contains(&t.base)
            })
            .cloned()
            .collect(),
        other => panic!("no books: {other:?}"),
    };
    for mut vt in types {
        vt.numbering.method = method;
        match api.execute(ledgerly_api::Command::AlterVoucherType(vt)) {
            Ok(ledgerly_core::Outcome::Value(_)) => {}
            other => panic!("the voucher type was not altered: {other:?}"),
        }
    }
    api
}

/// The sample company whose keyboard preset is the standard desktop keys (round s35).
fn godavari_standard_keys_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let mut company = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b.company.clone(),
        other => panic!("no books: {other:?}"),
    };
    company.keyboard_preset = Some("standard".to_owned());
    match api.alter_company(&company) {
        Ok(ledgerly_core::Outcome::Value(())) => api,
        other => panic!("the preset was not stored: {other:?}"),
    }
}

/// The sample company with a second Sales type, "Cash Sales", numbered CS/ (round s37).
fn godavari_two_sales_types_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let sales = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b
            .masters
            .voucher_types
            .values()
            .find(|t| t.base == ledgerly_model::BaseVoucherKind::Sales)
            .unwrap()
            .clone(),
        other => panic!("no books: {other:?}"),
    };
    let mut cash = ledgerly_model::VoucherType {
        id: ledgerly_core::VoucherTypeId(0),
        name: "Cash Sales".to_owned(),
        tally: None,
        ..sales
    };
    "CS/".clone_into(&mut cash.numbering.prefix);
    match api.execute(ledgerly_api::Command::CreateVoucherType(cash)) {
        Ok(ledgerly_core::Outcome::Value(_)) => api,
        other => panic!("the Cash Sales type was not created: {other:?}"),
    }
}

fn godavari_rcm_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let next = books.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let mut deccan = ledger(
        LedgerId(next),
        "Deccan Roadways",
        ReservedGroup::SundryCreditors,
    );
    deccan.party = Some(PartyDetails {
        registration: RegistrationType::Unregistered,
        gstin: None,
        pan: None,
        state: Some(state(27)),
        address: Address::default(),
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    let mut freight = ledger(
        LedgerId(next + 1),
        "GTA freight",
        ReservedGroup::PurchaseAccounts,
    );
    freight.gst = Some(GstClassification {
        hsn: Some(ledgerly_core::Hsn::parse("996791").unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(5))),
        nature: None,
        reverse_charge: true,
    });
    for l in [deccan, freight] {
        match api.execute(ledgerly_api::Command::CreateLedger(l)) {
            Ok(ledgerly_core::Outcome::Value(_)) => {}
            other => panic!("the ledger was not created: {other:?}"),
        }
    }
    api
}

/// [`godavari_rcm_file`] with "HDPE pipe coil 32 mm" set "Applicable for Reverse Charge" and the
/// freight ledger "Transport charges" (SAC 996791 at 5%) not set.
fn godavari_rcm_more_file(dir: &Path) -> Api {
    let mut api = godavari_rcm_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let mut hdpe = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name == "HDPE pipe coil 32 mm")
        .cloned()
        .unwrap();
    hdpe.reverse_charge = true;
    match api.execute(ledgerly_api::Command::AlterStockItem(hdpe)) {
        Ok(ledgerly_core::Outcome::Value(_)) => {}
        other => panic!("the item was not altered: {other:?}"),
    }
    let next = books.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let mut transport = ledger(
        LedgerId(next),
        "Transport charges",
        ReservedGroup::PurchaseAccounts,
    );
    transport.gst = Some(GstClassification {
        hsn: Some(ledgerly_core::Hsn::parse("996791").unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(5))),
        nature: None,
        reverse_charge: false,
    });
    match api.execute(ledgerly_api::Command::CreateLedger(transport)) {
        Ok(ledgerly_core::Outcome::Value(_)) => {}
        other => panic!("the ledger was not created: {other:?}"),
    }
    api
}

/// The sample company with Shree Ganesh Traders' PIN code taken out of its address, so the
/// e-Invoice cell of an invoice to it says what is missing.
fn godavari_buyer_no_pin_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let mut buyer = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Shree Ganesh Traders")
        .cloned()
        .unwrap();
    buyer.party.as_mut().unwrap().address.pincode = None;
    match api.execute(ledgerly_api::Command::AlterLedger(buyer)) {
        Ok(ledgerly_core::Outcome::Value(_)) => {}
        other => panic!("the ledger was not altered: {other:?}"),
    }
    api
}

/// The sample company with its period lock moved back to 1 Apr 2026, the day its books begin
/// (the engine allows moving a lock earlier, never before the books begin;
/// `ledgerly_engine::locks::lock_period`).
fn godavari_early_lock_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let begin = ledgerly_core::Date::from_calendar_date(2026, time::Month::April, 1).unwrap();
    match api.execute(ledgerly_api::Command::LockPeriod(begin)) {
        Ok(ledgerly_core::Outcome::Value(_)) => {}
        other => panic!("the lock was not moved: {other:?}"),
    }
    api
}

/// The TDS screen reporting on 15 Apr 2026 (round s31, `tds.statement-27q`).
fn tds_on_15_april_2026(_dir: &Path) -> Box<dyn ledgerly_app::Screen> {
    Box::new(ledgerly_app::screens::tds::TdsScreen::new(
        ledgerly_core::Date::from_calendar_date(2026, time::Month::April, 15).unwrap(),
    ))
}

/// `bytes` in base64url without padding, as a JWT writes its parts.
fn b64url(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..=chunk.len() {
            out.push(char::from(A[((n >> (18 - 6 * i)) & 63) as usize]));
        }
    }
    out
}

/// The IRN the capture responses carry (the NIC sandbox page's sample IRN).
const SAMPLE_IRN: &str = "11f8ef701fe294d4a14aad0b12457e62775d0fdc41a0acf05b74fbb2ddc47acb";

/// An IRP Generate IRN response for the sample's SI/0412, Ack Date 14 Nov 2026 16:42 IST, with the
/// e-way bill the IRP generated with it. Its signed QR code carries the fields of the e-invoice
/// JSON the engine writes for the invoice (a capture stand-in for the IRP, whose signature is not
/// verified), with `DocNo` replaced by `doc_no` when given: a response for another invoice.
fn sample_irn_response(dir: &Path, doc_no: Option<&str>) -> String {
    let source = dir.join("irn-source");
    std::fs::create_dir_all(&source).unwrap();
    let api = godavari_company_file(&source);
    let id = match api.einvoice_voucher("INV", "SI/0412") {
        Ok(ledgerly_core::Outcome::Value(id)) => id,
        other => panic!("SI/0412 is not in the sample: {other:?}"),
    };
    let json = match api.einvoice_json(id) {
        Ok(ledgerly_core::Outcome::Value(j)) => j,
        other => panic!("SI/0412 has no e-invoice JSON: {other:?}"),
    };
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let data = serde_json::json!({
        "SellerGstin": v["SellerDtls"]["Gstin"],
        "BuyerGstin": v["BuyerDtls"]["Gstin"],
        "DocNo": doc_no.map_or_else(|| v["DocDtls"]["No"].clone(), serde_json::Value::from),
        "DocTyp": v["DocDtls"]["Typ"],
        "DocDt": v["DocDtls"]["Dt"],
        "TotInvVal": v["ValDtls"]["TotInvVal"],
        "ItemCnt": v["ItemList"].as_array().map_or(0, Vec::len),
        "MainHsnCode": v["ItemList"][0]["HsnCd"],
        "Irn": SAMPLE_IRN,
    })
    .to_string();
    let payload = serde_json::json!({ "data": data, "iss": "NIC" }).to_string();
    let qr = format!(
        "{}.{}.c2lnbmF0dXJl",
        b64url(br#"{"alg":"RS256","typ":"JWT"}"#),
        b64url(payload.as_bytes())
    );
    serde_json::json!({
        "AckNo": 112_610_000_002_315_u64,
        "AckDt": "2026-11-14 16:42:00",
        "Irn": SAMPLE_IRN,
        "SignedQRCode": qr,
        "Status": "ACT",
        "EwbNo": 191_008_688_443_u64,
        "EwbDt": "2026-11-14 16:45:00",
        "EwbValidTill": "2026-11-15 23:59:00",
    })
    .to_string()
}

/// The sample company with SI/0412's IRN recorded. `cancelled`: its e-way bill and IRN are then
/// cancelled on the evening of 14 Nov; otherwise the invoice is re-dated 15 Nov after the IRN,
/// which its QR code no longer matches.
fn godavari_irn_file(dir: &Path, cancelled: bool) -> Api {
    let response = sample_irn_response(dir, None);
    let mut api = godavari_company_file(dir);
    let id = match api.einvoice_voucher("INV", "SI/0412") {
        Ok(ledgerly_core::Outcome::Value(id)) => id,
        other => panic!("SI/0412 is not in the sample: {other:?}"),
    };
    let ok = |out: Result<ledgerly_core::Outcome<()>, ledgerly_api::ApiError>, what: &str| match out
    {
        Ok(ledgerly_core::Outcome::Value(())) => {}
        other => panic!("{what}: {other:?}"),
    };
    let answer = ledgerly_api::parse_irp_response(&response).unwrap();
    ok(
        api.record_irn(id, &answer, ledgerly_api::IrnSource::ApiResponse),
        "the IRN was not recorded",
    );
    if cancelled {
        let ist = time::UtcOffset::from_hms(5, 30, 0).unwrap();
        let at = |h, m| {
            time::macros::date!(2026 - 11 - 14)
                .with_hms(h, m, 0)
                .unwrap()
                .assume_offset(ist)
        };
        api.set_clock(Clock::Fixed(at(18, 1)));
        ok(
            api.record_ewb_cancelled(
                id,
                ledgerly_model::edoc::EwbCancelReason::DataEntryMistake,
                "Wrong quantity",
            ),
            "the e-way bill was not cancelled",
        );
        api.set_clock(Clock::Fixed(at(18, 5)));
        ok(
            api.record_irn_cancelled(
                id,
                ledgerly_model::edoc::IrnCancelReason::DataEntryMistake,
                "Wrong quantity",
            ),
            "the IRN was not cancelled",
        );
        api.set_clock(sample_clock());
    } else {
        let books = match api.books() {
            Ok(ledgerly_core::Outcome::Value(b)) => b,
            other => panic!("no books: {other:?}"),
        };
        let mut voucher = books.vouchers.get(&id).cloned().unwrap();
        voucher.date = time::macros::date!(2026 - 11 - 15);
        match api.execute(ledgerly_api::Command::AlterVoucher(voucher)) {
            Ok(ledgerly_core::Outcome::Value(_)) => {}
            other => panic!("SI/0412 was not altered: {other:?}"),
        }
    }
    api
}

/// The sample company with e-invoicing applicable from 1 Nov 2026 (the mock's date) and
/// SI/0412's IRN recorded from [`sample_irn_response`].
fn godavari_einvoicing_file(dir: &Path) -> Api {
    let response = sample_irn_response(dir, None);
    let mut api = godavari_company_file(dir);
    let id = match api.einvoice_voucher("INV", "SI/0412") {
        Ok(ledgerly_core::Outcome::Value(id)) => id,
        other => panic!("SI/0412 is not in the sample: {other:?}"),
    };
    let answer = ledgerly_api::parse_irp_response(&response).unwrap();
    match api.record_irn(id, &answer, ledgerly_api::IrnSource::ApiResponse) {
        Ok(ledgerly_core::Outcome::Value(())) => {}
        other => panic!("the IRN was not recorded: {other:?}"),
    }
    match api.set_einvoice_applicable_from(Some(time::macros::date!(2026 - 11 - 01))) {
        Ok(ledgerly_core::Outcome::Value(())) => {}
        other => panic!("the e-invoicing date was not set: {other:?}"),
    }
    api
}

/// [`Fixture::GodavariEInvoicingCancel`]: SI/0417's IRN (a fixture value) recorded by hand,
/// acknowledged at 09:12 IST on the sample's today; the capture clock is 10:00 IST.
fn godavari_einvoicing_cancel_file(dir: &Path) -> Api {
    let mut api = godavari_einvoicing_file(dir);
    let id = match api.einvoice_voucher("INV", "SI/0417") {
        Ok(ledgerly_core::Outcome::Value(id)) => id,
        other => panic!("SI/0417 is not in the sample: {other:?}"),
    };
    let ist = time::UtcOffset::from_hms(5, 30, 0).unwrap();
    let ack = ledgerly_sample::today()
        .unwrap()
        .with_hms(9, 12, 0)
        .unwrap()
        .assume_offset(ist);
    match api.record_irn_manual(
        id,
        "4b1f0c9e2d7a6b5c8e3f1a0d9c2b7e6f5a4d3c2b1a0f9e8d7c6b5a4f3e2d1c0b",
        112_610_000_002_399,
        ack,
    ) {
        Ok(ledgerly_core::Outcome::Value(())) => {}
        other => panic!("SI/0417's IRN was not recorded: {other:?}"),
    }
    api
}

/// The sample company with no 2B file, no IMS action and no filing recorded.
/// The composition sample in `dir`, with its Manufacturer category when `category`.
fn composition_file(dir: &Path, category: bool) -> Api {
    let path = dir.join("snapshot-composition.ledgerly");
    let _removed = std::fs::remove_file(&path);
    if category {
        ledgerly_sample::composition::create_composition(&path, sample_clock()).unwrap()
    } else {
        ledgerly_sample::composition::create_composition_without_category(&path, sample_clock())
            .unwrap()
    }
}

fn tds_file(dir: &Path, enabled: bool) -> Api {
    let path = dir.join("snapshot-tds.ledgerly");
    let _removed = std::fs::remove_file(&path);
    if enabled {
        ledgerly_sample::tds::create_tds(&path, sample_clock()).unwrap()
    } else {
        ledgerly_sample::tds::create_tds_not_enabled(&path, sample_clock()).unwrap()
    }
}

fn payroll_file(dir: &Path, set: bool) -> Api {
    let path = dir.join("snapshot-payroll.ledgerly");
    let _removed = std::fs::remove_file(&path);
    if set {
        ledgerly_sample::payroll::create_payroll(&path, sample_clock()).unwrap()
    } else {
        ledgerly_sample::payroll::create_payroll_masters(&path, sample_clock()).unwrap()
    }
}

fn payroll_filed_file(dir: &Path) -> Api {
    let path = dir.join("snapshot-payroll-filed.ledgerly");
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::payroll::create_payroll_filed(&path, sample_clock()).unwrap()
}

/// `payroll_file(dir, set)` with the F11 switches "Maintain Payroll" (`maintain`) and "Enable
/// Payroll Statutory" (`statutory`) stored through the engine.
fn payroll_features_file(dir: &Path, set: bool, maintain: bool, statutory: bool) -> Api {
    let mut api = payroll_file(dir, set);
    let features = ledgerly_api::payroll::masters::PayrollFeatures {
        maintain,
        statutory,
    };
    match api.set_payroll_features(&features).unwrap() {
        ledgerly_core::Outcome::Value(()) => api,
        ledgerly_core::Outcome::Unsupported(u) => panic!("{u:?}"),
    }
}

/// The sample company in `dir/encrypted-backup`, its backup folder emptied and then given one
/// encrypted backup of the same company: a copy of the file, encrypted with a capture-only
/// password, backed up into the folder (round s32, the mock's `backup.restore-encrypted`).
fn godavari_encrypted_backup_file(dir: &Path) -> Api {
    let own = dir.join("encrypted-backup");
    let api = godavari_company_file(&own);
    let folder = api.default_backup_folder();
    let _removed = std::fs::remove_dir_all(&folder);
    let scratch = own.join("scratch");
    let _removed = std::fs::remove_dir_all(&scratch);
    let plain = api.back_up_into(&scratch).unwrap();
    let copy = scratch
        .join("copy")
        .join(api.company_file().file_name().unwrap());
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::rename(&plain, &copy).unwrap();
    let mut encrypted = Api::open(&copy).unwrap();
    encrypted.set_clock(sample_clock());
    let _key = encrypted.encrypt_company("capture-only vault").unwrap();
    let _backup = encrypted.back_up_into(&folder).unwrap();
    drop(encrypted);
    let _removed = std::fs::remove_dir_all(&scratch);
    api
}

/// The sample company in `dir/scheduled-backups`, its backup folder emptied and then given the
/// mock's backups (`BK_ROWS`, round s49): with a daily schedule and the incremental method (the
/// default), a full scheduled backup on 19 Nov 2026 at 03:35 UTC, backups of changes only on
/// 20 Nov at 03:42 and 21 Nov at 04:01, and a manual backup on 21 Nov at 10:30.
fn godavari_scheduled_backups_file(dir: &Path) -> Api {
    use time::macros::datetime;
    let own = dir.join("scheduled-backups");
    let mut api = godavari_company_file(&own);
    let folder = api.default_backup_folder();
    let _removed = std::fs::remove_dir_all(&folder);
    api.set_backup_settings(&ledgerly_api::BackupSettings {
        folder: None,
        frequency: ledgerly_api::BackupFrequency::Daily,
        keep: ledgerly_api::DEFAULT_KEEP,
    })
    .unwrap();
    for at in [
        datetime!(2026-11-19 03:35 UTC),
        datetime!(2026-11-20 03:42 UTC),
        datetime!(2026-11-21 04:01 UTC),
    ] {
        api.set_clock(Clock::Fixed(at));
        let _taken = api.run_scheduled_backup().unwrap().unwrap();
    }
    api.set_clock(Clock::Fixed(datetime!(2026-11-21 10:30 UTC)));
    let _manual = api.back_up_now().unwrap();
    api.set_clock(sample_clock());
    api
}

fn godavari_no_2b_file(dir: &Path) -> Api {
    let path = ledgerly_sample::path_under(dir);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _removed = std::fs::remove_file(&path);
    ledgerly_sample::create_without_2b(&path, sample_clock()).unwrap()
}

/// The sample company with the fixed-answers test provider attached and one bill-photo draft,
/// the mock's review queue row "Rupa Polymers, bill RP/5521" (index.html `REVIEW_ITEMS`, q1, from
/// the bill of `billDraft`: taxable 68,000.00 and IGST 12,240.00 from a Gujarat supplier). The
/// draft is stored through `Api::record_ai_draft` as the bill reader stores one; its figure in
/// the queue is the engine's check of it, not a number written here.
/// Whether the capture's model fetcher holds every request until the process ends
/// ([`Fixture::GodavariOcrHeld`]); otherwise it answers at once with fictional bytes.
static HOLD_FETCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The bytes the capture's fetcher answers with: not a model, so the download refuses them (their
/// SHA-256 is the one the mock's `ai.ai-settings.local-download-failed` shows).
const FICTIONAL_MODEL_BYTES: &[u8] = b"fictional bytes, not the model";

/// The capture's model fetcher: never opens a connection.
#[derive(Debug)]
struct CaptureFetch;

impl ledgerly_api::ModelFetch for CaptureFetch {
    fn get(&self, _url: &str) -> Result<Vec<u8>, ledgerly_api::AssistError> {
        while HOLD_FETCH.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        Ok(FICTIONAL_MODEL_BYTES.to_vec())
    }
}

/// The capture's OCR reader: a fixed status, reading nothing (the bill shots attach the
/// fixed-answers provider, which answers first).
#[derive(Debug)]
struct CaptureReader(bool);

impl ledgerly_api::BillOcr for CaptureReader {
    fn info(&self) -> ledgerly_api::ProviderInfo {
        ledgerly_api::ProviderInfo {
            name: "ocrs".to_owned(),
            version: ledgerly_api::OCRS_VERSION.to_owned(),
            place: ledgerly_api::ProviderPlace::ThisComputer,
        }
    }
    fn status(&self) -> ledgerly_api::ProviderStatus {
        if self.0 {
            ledgerly_api::ProviderStatus::Ready
        } else {
            ledgerly_api::ProviderStatus::NotInstalled {
                reason:
                    "the OCR model files are not there: text-detection.onnx, text-recognition.onnx"
                        .to_owned(),
            }
        }
    }
    fn read_png(
        &self,
        _png: &[u8],
        _sha256: &str,
        _cancel: &ledgerly_core::CancelToken,
    ) -> Result<ledgerly_api::OcrOutput, ledgerly_api::AssistError> {
        Err(ledgerly_api::AssistError::Output {
            reason: "the capture's reader reads nothing".to_owned(),
        })
    }
}

/// `api` with the capture's reader attached, ready or not, and the fetcher held or not.
fn with_reader(mut api: Api, ready: bool, hold: bool) -> Api {
    HOLD_FETCH.store(hold, std::sync::atomic::Ordering::SeqCst);
    api.attach_bill_ocr(Arc::new(CaptureReader(ready)));
    api
}

/// Registers the capture's OCR setup: its reader and fetcher over a folder under the output
/// folder, never the user's.
/// Round s49: the print service of every capture is a stand-in in `out/print-service`, so the
/// preview shows the mock's printers (`PRINTERS`: `Office_Laser`, the default, and `Accounts_Inkjet`)
/// and Print reaches no real printer: its `lp` reads the job and answers with request 12.
/// The stand-in is a shell script, so it is installed on Unix only (captures run on Linux).
#[cfg(unix)]
fn use_capture_printers(out: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = out.join("print-service");
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, body: &str| {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    };
    let lpstat = write(
        "lpstat",
        "case \"$1\" in -e) printf 'Accounts_Inkjet\\nOffice_Laser\\n' ;; \
         -d) echo 'system default destination: Office_Laser' ;; esac",
    );
    let lp = write(
        "lp",
        "cat > /dev/null\necho \"request id is $2-12 (1 file(s))\"",
    );
    let _first = ledgerly_app::printer::use_for_this_process(Some(
        ledgerly_app::printer::Spooler::with_commands(lp, lpstat),
    ));
}

/// Elsewhere no stand-in is installed: captures are taken on Linux only, and on Windows the
/// system has no print service of this kind, so the preview says so and nothing is printed.
#[cfg(not(unix))]
fn use_capture_printers(_out: &Path) {}

fn use_capture_ocr(out: &Path) {
    ledgerly_app::ocr_setup::use_ocr_setup(ledgerly_app::ocr_setup::OcrSetup {
        dir: out.join("ocr-models-capture"),
        reader: Arc::new(|_dir: &Path| -> Arc<dyn ledgerly_api::BillOcr> {
            Arc::new(CaptureReader(true))
        }),
        fetch: Arc::new(CaptureFetch),
    });
}

fn godavari_assistant_file(dir: &Path) -> Api {
    use ledgerly_api::{
        AiFeature, DraftLine, FIXED_ANSWERS_NAME, FixedAnswers, NewAiDraft, Proposal, SourceRef,
        Transcribed, VoucherDraft,
    };
    fn on_bill<T>(value: T, top: u32) -> Transcribed<T> {
        Transcribed {
            value,
            source: SourceRef::Document {
                doc_hash: "9f3c".repeat(16),
                page: 1,
                bbox: [40, top, 400, 18],
            },
            confidence_permille: 930,
        }
    }
    let mut api = godavari_company_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let ledger = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == name)
            .map(|l| l.id)
            .unwrap()
    };
    let hash = "9f3c".repeat(16);
    let line = |name: &str, side, rupees: i64, top| DraftLine {
        ledger_name: on_bill(name.to_owned(), top),
        ledger: Some(ledger(name)),
        side,
        amount: on_bill(Paise::new(rupees * 100), top),
    };
    let draft = VoucherDraft {
        kind: ledgerly_model::BaseVoucherKind::Purchase,
        date: Some(on_bill(
            Date::from_calendar_date(2026, time::Month::November, 17).unwrap(),
            60,
        )),
        party_name: Some(on_bill("Rupa Polymers".to_owned(), 20)),
        party: Some(ledger("Rupa Polymers")),
        invoice_number: Some(on_bill("RP/5521".to_owned(), 60)),
        supplier_gstin: Some(on_bill("24ZZZZZ0004Z1ZS".to_owned(), 40)),
        lines: vec![
            line("Purchases", ledgerly_core::DrCr::Dr, 68_000, 300),
            line("IGST", ledgerly_core::DrCr::Dr, 12_240, 330),
            line("Rupa Polymers", ledgerly_core::DrCr::Cr, 80_240, 360),
        ],
        items: Vec::new(),
        document_total: Some(on_bill(Paise::new(8_024_000), 360)),
        document_tax: Some(on_bill(Paise::new(1_224_000), 330)),
        create_ledgers: Vec::new(),
        narration: "Rupa Polymers, bill RP/5521".to_owned(),
        place_of_supply: None,
        round_off: None,
        item_rows_seen: None,
    };
    api.attach_assistant(Box::new(FixedAnswers::new()));
    api.record_ai_draft(NewAiDraft {
        feature: AiFeature::BillReading,
        provider: FIXED_ANSWERS_NAME.to_owned(),
        model_version: "s21-1".to_owned(),
        prompt_template_version: "ocr/1".to_owned(),
        input_label: "IMG_2041.jpg".to_owned(),
        input_hash: hash.clone(),
        proposal: Proposal::VoucherDraft(Box::new(draft)),
        confidence_permille: 930,
    })
    .unwrap();
    // The cloud provider of the mock's `ai-settings.cloud` (index.html, `SCREENS['ai-settings']`):
    // a fictional endpoint on the reserved `.invalid` domain, never called. The key is in the
    // capture tool's in-memory vault (`capture_vault`), never in the file.
    api.set_cloud_settings(&ledgerly_api::CloudSettings {
        endpoint: Some("https://llm.example.invalid/v1".to_owned()),
        format: Some("chat-completions".to_owned()),
        model: Some("model-x".to_owned()),
        bill_model: None,
        words_model: None,
    })
    .unwrap();
    // The fixture is handed to the shell directly, not through the welcome screen's hand-over,
    // so it gets the vault here, as the hand-over would give it the OS keychain.
    api.attach_key_vault(capture_vault());
    api
}

/// The sentence of the mock's `quick-entry.proposal` (index.html `QE.proposal`).
const RENT_WORDS: &str = "paid rent 25k to Sharma Properties from Saptagiri";
/// The sentence of the mock's `quick-entry.unknown-ledger` (index.html `QE['unknown-ledger']`).
const RAMESH_WORDS: &str = "Ramesh ko 5000 cash diya";
/// A sentence the reader refuses: the recorded answer calls it a contra voucher, and plain words
/// draft payments and receipts only (`nl_entry`), the mock's `quick-entry.read-failed`.
const CONTRA_WORDS: &str = "moved 10k from cash to Saptagiri";
/// The questions of the mock's `ai.ask.*` states (index.html `askAiRender`).
const OWED_QUESTION: &str = "who owes us money?";
/// A forecast: no report answers it (`ai.ask.unsupported`).
const FORECAST_QUESTION: &str = "what will my profit be next quarter?";
/// A question whose recorded query names a date it does not say (`ai.ask.failed`).
const LAST_WEEK_QUESTION: &str = "day book for last week";

/// A recorded report query with no ledger and, at most, a from date.
fn ask_query(report: &str, from: Option<ledgerly_core::Date>) -> ledgerly_api::ReportQuery {
    ledgerly_api::ReportQuery {
        report: report.to_owned(),
        from,
        to: None,
        ledger_names: Vec::new(),
    }
}

/// [`godavari_assistant_file`] with the tier set to this computer and the fixed-answers provider
/// given the model answers for the two sentences above. The answers are written here as a model
/// would answer the plain-words prompt; the real reader (`nl_entry`) parses them, resolves the
/// names against the sample's ledgers and copies the typed amounts, and the engine balances the
/// draft. No figure is written here.
fn godavari_words_file(dir: &Path) -> Api {
    let mut api = godavari_assistant_file(dir);
    api.set_ai_tier(ledgerly_api::AiTier::Local).unwrap();
    api.attach_assistant(Box::new(
        ledgerly_api::FixedAnswers::new()
            .with_text(
                RENT_WORDS,
                "{\"kind\":\"payment\",\"amount_text\":\"25k\",\"date_text\":null,\"party_name\":\"rent\",\"account_name\":\"Saptagiri\",\"narration\":\"rent Sharma Properties\",\"confidence_permille\":900}",
            )
            .with_text(
                CONTRA_WORDS,
                "{\"kind\":\"contra\",\"amount_text\":\"10k\",\"date_text\":null,\"party_name\":\"Saptagiri\",\"account_name\":\"cash\",\"narration\":\"moved\",\"confidence_permille\":900}",
            )
            .with_text(
                RAMESH_WORDS,
                "{\"kind\":\"payment\",\"amount_text\":\"5000\",\"date_text\":null,\"party_name\":\"Ramesh\",\"account_name\":\"cash\",\"narration\":\"Ramesh\",\"confidence_permille\":800}",
            )
            .with_question(OWED_QUESTION, ask_query("receivables", None))
            .with_question(FORECAST_QUESTION, ask_query("unsupported", None))
            // A date the question does not say: the check refuses it (mock `ai.ask.failed`).
            .with_question(
                LAST_WEEK_QUESTION,
                ask_query("day_book", Some(date!(2026 - 11 - 14))),
            ),
    ));
    api
}

/// The fixture bill photo: a fictional Rupa Polymers tax invoice drawn for the captures (the
/// mock's `billImage`, with a fictional address).
const BILL_PNG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/examples/fixtures/rupa-bill.png"
);
/// A stand-in PDF of the same bill, for the mock's `purchase-bill.error`: this build reads PNG
/// photos only.
const BILL_PDF: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/fixtures/RP-5521.pdf");

/// [`godavari_assistant_file`] with the tier set to this computer and the fixed-answers provider
/// holding the text lines of [`BILL_PNG`], as an OCR engine would return them: every printed line
/// with its box in image pixels, measured when the image was drawn. The real bill reader drafts
/// them; no figure is written here.
fn godavari_bill_file(dir: &Path) -> Api {
    godavari_bill_file_read_at(dir, 930)
}

/// [`godavari_bill_file`] as the `ocrs` reader returns the lines: `ocrs` gives no confidence, so
/// every line carries `NEEDS_REVIEW_PERMILLE` (coordinator decision 2026-11-27).
fn godavari_bill_ocrs_file(dir: &Path) -> Api {
    godavari_bill_file_read_at(dir, ledgerly_api::NEEDS_REVIEW_PERMILLE)
}

/// The bill fixture with every text line at `confidence_permille`.
fn godavari_bill_file_read_at(dir: &Path, confidence_permille: u16) -> Api {
    let ocr = godavari_bill_lines(confidence_permille);
    let mut api = godavari_assistant_file(dir);
    api.set_ai_tier(ledgerly_api::AiTier::Local).unwrap();
    api.attach_assistant(Box::new(
        ledgerly_api::FixedAnswers::new().with_document(ocr),
    ));
    api
}

/// The SHA-256 of the file at `path`, as the provider's recording is keyed.
fn sha256_of(path: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(std::fs::read(path).unwrap())
        .iter()
        .fold(String::new(), |mut hex, b| {
            use std::fmt::Write as _;
            write!(hex, "{b:02x}").unwrap();
            hex
        })
}

/// The text lines of the fixture bill photo `examples/fixtures/rupa-bill.png`, each at
/// `confidence_permille`.
fn godavari_bill_lines(confidence_permille: u16) -> ledgerly_api::OcrOutput {
    let doc_hash = sha256_of(BILL_PNG);
    let lines = [
        ("RUPA POLYMERS", [193, 35, 172, 16]),
        (
            "Unit 12, Sample Polymer Park, Ahmedabad 382445",
            [72, 65, 415, 14],
        ),
        ("GSTIN 24ZZZZZ0004Z1ZS", [185, 87, 190, 11]),
        ("TAX INVOICE", [230, 119, 99, 11]),
        ("Supplier: Rupa Polymers", [30, 153, 208, 14]),
        ("Invoice No: RP/5521", [30, 175, 172, 12]),
        ("Date: 17/11/2026", [330, 175, 145, 12]),
        ("To: Godavari Drip & Pump Works, Pune", [30, 203, 325, 14]),
        ("GSTIN 27ZZZZZ0000Z1ZQ  POS: 27", [30, 225, 271, 13]),
        (
            "Description        HSN   Qty    Rate    Amount",
            [30, 267, 415, 14],
        ),
        (
            "HDPE PIPE COIL 32MM 3917   20 2500.00  50000.00",
            [30, 297, 424, 11],
        ),
        (
            "BALL VALVE 2\" PVC   8481  100  180.00  18000.00",
            [30, 321, 424, 11],
        ),
        ("Taxable Value 68,000.00", [30, 359, 208, 13]),
        ("IGST @ 18% 12,240.00", [30, 383, 181, 13]),
        ("Total 80,240.00", [30, 413, 135, 13]),
        (
            "Rupees Eighty Thousand Two Hundred Forty Only",
            [30, 449, 406, 14],
        ),
        (
            "Bank: Krishnaveni Commercial Bank A/c XXXXXX2210",
            [30, 479, 434, 12],
        ),
        ("for RUPA POLYMERS", [330, 543, 154, 11]),
    ];
    ledgerly_api::OcrOutput {
        doc_hash,
        lines: lines
            .into_iter()
            .map(|(text, bbox)| ledgerly_api::OcrLine {
                page: 1,
                text: text.to_owned(),
                bbox,
                confidence_permille,
                tilt_permille: None,
            })
            .collect(),
    }
}

/// The capture's OCR reader for the cloud bill shots: ready, and reading the fixture bill's lines
/// as `ocrs` gives them, with no confidence.
#[derive(Debug)]
struct CaptureBillReader;

impl ledgerly_api::BillOcr for CaptureBillReader {
    fn info(&self) -> ledgerly_api::ProviderInfo {
        CaptureReader(true).info()
    }
    fn status(&self) -> ledgerly_api::ProviderStatus {
        ledgerly_api::ProviderStatus::Ready
    }
    fn read_png(
        &self,
        _png: &[u8],
        _sha256: &str,
        _cancel: &ledgerly_core::CancelToken,
    ) -> Result<ledgerly_api::OcrOutput, ledgerly_api::AssistError> {
        Ok(godavari_bill_lines(ledgerly_api::NEEDS_REVIEW_PERMILLE))
    }
}

/// The capture's cloud transport: never opens a connection. The cloud shots photograph the
/// confirmation, the held worker and the refusal, none of which sends.
#[derive(Debug)]
struct CaptureCloud;

impl ledgerly_api::CloudTransport for CaptureCloud {
    fn post(
        &self,
        _request: &ledgerly_api::CloudRequest,
    ) -> Result<ledgerly_api::CloudResponse, ledgerly_api::AssistError> {
        Err(ledgerly_api::AssistError::Network {
            reason: "the capture tool sends nothing".to_owned(),
        })
    }
}

/// The capture tool's answer to a 2B explanation: the cause the mock's `recon-explain` names
/// (`line_missing_from_voucher`), in the Messages envelope. Nothing is sent anywhere.
struct CaptureExplainCloud;

impl ledgerly_api::CloudTransport for CaptureExplainCloud {
    fn post(
        &self,
        _request: &ledgerly_api::CloudRequest,
    ) -> Result<ledgerly_api::CloudResponse, ledgerly_api::AssistError> {
        Ok(ledgerly_api::CloudResponse {
            status: 200,
            body: r#"{"content":[{"type":"text","text":"{\"cause\": \"line_missing_from_voucher\"}"}]}"#
                .to_owned(),
        })
    }
}

/// [`godavari_cloud_bill_file`] with [`CaptureExplainCloud`]: X on Nilgiri's NST/1145 goes the
/// whole cloud path and comes back with the mock's cause.
fn godavari_explain_file(dir: &Path) -> Api {
    let mut api = godavari_cloud_bill_file(dir);
    // The explanation goes to the provider's general model (`cloud_model_for`).
    api.set_cloud_settings(&ledgerly_api::CloudSettings {
        format: Some("messages".to_owned()),
        model: Some("claude-sonnet-5-5".to_owned()),
        ..ledgerly_api::CloudSettings::default()
    })
    .unwrap();
    api.attach_cloud_transport(Box::new(CaptureExplainCloud))
        .unwrap();
    api
}

/// The KSK INDORE line's row in the sample statement (`saptagiri-nov-2026.mt940`, its `:61:`
/// line counted from 1).
const KSK_ROW: u32 = 23;

/// The sample company with an assistant suggestion on the bank screen, as the mock's
/// `bank.ai-suggestions` (L09, KSK INDORE to RC/0219). RC/0219 is moved from 20 Nov to 14 Nov, six
/// days from the line and past the exact matcher's three, and given the NEFT bank details the
/// seed leaves out of an uncleared line; the test provider names it for the line. The tier is
/// this computer.
/// The sample company with the mock's saved bank rules (`BANK_RULES` in
/// `design/mock-v2/index.html`): 1, "SMS ALERT*" on a withdrawal to Bank charges; 2,
/// "*CITY POWER*" on a withdrawal to Electricity.
fn godavari_bank_rules_file(dir: &Path) -> Api {
    use ledgerly_api::{LineDirection, MatchRule};
    let mut api = godavari_company_file(dir);
    let books = match api.books().unwrap() {
        ledgerly_core::Outcome::Value(b) => b,
        ledgerly_core::Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let named = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == name)
            .unwrap()
            .id
    };
    let rules = [
        ("SMS ALERT*", named("Bank charges")),
        ("*CITY POWER*", named("Electricity")),
    ];
    for (pattern, ledger) in rules {
        let rule = MatchRule {
            pattern: pattern.to_owned(),
            ledger,
            direction: Some(LineDirection::Withdrawal),
        };
        match api.add_bank_rule(&rule).unwrap() {
            ledgerly_core::Outcome::Value(()) => {}
            ledgerly_core::Outcome::Unsupported(u) => panic!("{u:?}"),
        }
    }
    api
}

fn godavari_bank_ai_file(dir: &Path) -> Api {
    use ledgerly_api::{FixedAnswers, MatchSuggestion};
    use ledgerly_model::{BankAllocation, InstrumentKind};
    let mut api = godavari_company_file(dir);
    let books = match api.books().unwrap() {
        ledgerly_core::Outcome::Value(b) => b,
        ledgerly_core::Outcome::Unsupported(u) => panic!("{u:?}"),
    };
    let bank = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Saptagiri Commercial Bank A/c")
        .unwrap()
        .id;
    let mut receipt = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("RC/0219"))
        .cloned()
        .unwrap();
    receipt.date = date!(2026 - 11 - 14);
    for line in &mut receipt.ledger_lines {
        if line.ledger == bank {
            line.rare.bank = Some(BankAllocation {
                instrument: InstrumentKind::Neft,
                instrument_number: None,
                instrument_date: None,
                bank_date: None,
                favouring: None,
            });
        }
    }
    let rc = receipt.id;
    run(&mut api, Command::AlterVoucher(receipt));
    api.attach_assistant(Box::new(FixedAnswers::new().with_bank_line(
        KSK_ROW,
        MatchSuggestion {
            statement_row: KSK_ROW,
            vouchers: vec![rc],
            ledger_name: None,
            reason: "KSK is the alias of Kisan Seva Kendra (Indore)".to_owned(),
            confidence_permille: 600,
        },
    )));
    api.set_ai_tier(ledgerly_api::AiTier::Local).unwrap();
    api
}

/// [`godavari_assistant_file`] on the cloud tier with the Messages format and its default URL
/// and models (`ledgerly-api`'s `s21_cloud_provider`), the capture's bill reader and a transport
/// that never sends: the mock's `ai.purchase-bill.cloud-*` states.
fn godavari_cloud_bill_file(dir: &Path) -> Api {
    let mut api = godavari_assistant_file(dir);
    api.set_cloud_settings(&ledgerly_api::CloudSettings {
        format: Some("messages".to_owned()),
        ..ledgerly_api::CloudSettings::default()
    })
    .unwrap();
    api.attach_bill_ocr(Arc::new(CaptureBillReader));
    api.attach_cloud_transport(Box::new(CaptureCloud)).unwrap();
    api.set_ai_tier(ledgerly_api::AiTier::Cloud).unwrap();
    api
}

/// The sample company with the tier set to this computer and no provider: nothing can read a
/// sentence, as in this build, which links no local model runtime.
fn godavari_no_model_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    api.set_ai_tier(ledgerly_api::AiTier::Local).unwrap();
    api
}

/// The capture tool's key vault: in memory, holding a fictional key for the sample company
/// (account `company-<id>-<name>`). Nothing reaches the OS keychain or the network.
fn capture_vault() -> Box<dyn ledgerly_api::KeyVault> {
    Box::new(ledgerly_api::MemoryVault::with_key(
        ledgerly_api::KEY_SERVICE,
        &format!("company-1-{}", ledgerly_sample::NAME),
        "fictional-capture-key",
    ))
}

/// A reverse-charge GTA purchase `number` of `rupees` from `deccan`, dated `on` and supplied
/// `supply`, with the engine's tax lines and the bill `bill` opened for its party.
fn rcm_purchase(
    api: &Api,
    id: u64,
    (deccan, freight): (LedgerId, LedgerId),
    number: &str,
    (on, supply): (Date, Date),
    (rupees, bill): (i64, &str),
) -> Voucher {
    let mut v = voucher(id, BaseVoucherKind::Purchase, on, vec![dr(freight, rupees)]);
    v.number = Some(number.to_owned().into());
    v.mode = VoucherMode::AccountingInvoice;
    v.party = Some(deccan);
    v.place_of_supply = Some(state(27));
    v.reverse_charge = true;
    v.rare.supply_date = Some(supply);
    let built = match api.invoice_gst(&v) {
        Ok(ledgerly_core::Outcome::Value(built)) => built,
        other => panic!("the engine did not build the purchase: {other:?}"),
    };
    let mut lines = built.ledger_lines;
    lines[0].bills = vec![BillAllocation {
        kind: BillRefKind::New,
        name: bill.to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::cr(Paise::new(rupees * 100)),
    }]
    .into();
    v.ledger_lines = lines.into();
    v.gst = Some(Box::new(built.stored));
    v
}

/// The sample company with the documents of a reverse-charge purchase (round s71): Deccan Roadways
/// (unregistered, Pune, bill-wise), "GTA freight", an earlier purchase of 8,000.00 whose
/// recipient's invoice was issued as RC/26-27/0001, PB/0145 of 10,000.00 on 21 Nov 2026 (supplied
/// 18 Nov, bill DR/0457) and its payment in full the same day. With `altered`, PB/0145's invoice
/// is issued as RC/26-27/0002 and the purchase is then altered to 12,000.00.
fn godavari_rcm_documents_file(dir: &Path, altered: bool) -> Api {
    let mut api = godavari_company_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let next = books.masters.ledgers.keys().map(|id| id.0).max().unwrap() + 1;
    let next_voucher = books.vouchers.keys().map(|k| k.0).max().unwrap() + 1;
    let cash = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Cash")
        .map(|l| l.id)
        .expect("the sample has a Cash ledger");
    let (deccan_id, freight_id) = (LedgerId(next), LedgerId(next + 1));
    let mut deccan = ledger(deccan_id, "Deccan Roadways", ReservedGroup::SundryCreditors);
    deccan.bill_wise = Some(BillWiseConfig {
        default_credit_days: None,
    });
    deccan.party = Some(PartyDetails {
        registration: RegistrationType::Unregistered,
        gstin: None,
        pan: None,
        state: Some(state(27)),
        address: Address {
            lines: vec![
                "Gate 3, Sample Transport Nagar".to_owned(),
                "Pune".to_owned(),
            ],
            pincode: Some("411044".to_owned()),
            state: Some(state(27)),
            country: String::new(),
        },
        price_level: None,
        uin: None,
        ecommerce_operator: None,
        registration_changes: Vec::new(),
    });
    let mut freight = ledger(freight_id, "GTA freight", ReservedGroup::PurchaseAccounts);
    freight.gst = Some(GstClassification {
        hsn: Some(ledgerly_core::Hsn::parse("996791").unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(5))),
        nature: None,
        reverse_charge: true,
    });
    for l in [deccan, freight] {
        run(&mut api, Command::CreateLedger(l));
    }
    let parties = (deccan_id, freight_id);
    let earlier = rcm_purchase(
        &api,
        next_voucher,
        parties,
        "PB/0139R",
        (date!(2026 - 11 - 08), date!(2026 - 11 - 08)),
        (8_000, "DR/0450"),
    );
    run(&mut api, Command::PostVoucher(earlier));
    let main_id = next_voucher + 1;
    let main = |api: &Api, rupees: i64| {
        rcm_purchase(
            api,
            main_id,
            parties,
            "PB/0145",
            (date!(2026 - 11 - 21), date!(2026 - 11 - 18)),
            (rupees, "DR/0457"),
        )
    };
    let post = Command::PostVoucher(main(&api, 10_000));
    run(&mut api, post);
    let mut party_line = dr(deccan_id, 10_000);
    party_line.bills = vec![BillAllocation {
        kind: BillRefKind::Against,
        name: "DR/0457".to_owned(),
        due_date: None,
        credit_days: None,
        amount: SignedAmount::dr(Paise::new(1_000_000)),
    }]
    .into();
    let payment = voucher(
        main_id + 1,
        BaseVoucherKind::Payment,
        date!(2026 - 11 - 21),
        vec![party_line, cr(cash, 10_000)],
    );
    run(&mut api, Command::PostVoucher(payment));
    let setup = ledgerly_api::PrintSetup::default();
    let issued = api
        .issue_rcm_self_invoice(
            VoucherId(next_voucher),
            "RC/26-27/0001",
            date!(2026 - 11 - 12),
            date!(2026 - 11 - 08),
            &setup,
        )
        .unwrap();
    assert!(matches!(issued, ledgerly_core::Outcome::Value(_)));
    if altered {
        let issued = api
            .issue_rcm_self_invoice(
                VoucherId(main_id),
                "RC/26-27/0002",
                date!(2026 - 11 - 21),
                date!(2026 - 11 - 18),
                &setup,
            )
            .unwrap();
        assert!(matches!(issued, ledgerly_core::Outcome::Value(_)));
        let alter = Command::AlterVoucher(main(&api, 12_000));
        run(&mut api, alter);
    }
    api
}

/// The sample company with monthly filing recorded and two supplier bills paid after their 180th
/// days (round s72), the mock's `gst.unpaid-bills-reavailed`: KP/2231 (Kaveri Packaging, 75,520.00)
/// paid 30,208.00 on 25 Jun 2027 and 45,312.00 on 12 Jul 2027, and NST/1145 (Nilgiri Steel,
/// 1,18,000.00) paid 59,000.00 on 28 Jun 2027, each from Cash against the bill. Worked by hand in
/// the mock's `REAVAIL` comment.
fn godavari_paid_late_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let recorded = api
        .set_gst_filing(ledgerly_api::GstFiling::Monthly)
        .unwrap();
    assert!(matches!(recorded, ledgerly_core::Outcome::Value(())));
    let (kaveri, nilgiri, cash, first) = {
        let ledgerly_core::Outcome::Value(books) = api.books().unwrap() else {
            panic!("the sample's books are not readable");
        };
        let find = |name: &str| {
            books
                .masters
                .ledgers
                .values()
                .find(|l| l.name == name)
                .map(|l| l.id)
                .unwrap()
        };
        (
            find("Kaveri Packaging Pvt Ltd"),
            find("Nilgiri Steel Traders"),
            find("Cash"),
            books.vouchers.keys().map(|k| k.0).max().unwrap() + 1,
        )
    };
    let payments = [
        (kaveri, "KP/2231", date!(2027 - 06 - 25), 30_208),
        (kaveri, "KP/2231", date!(2027 - 07 - 12), 45_312),
        (nilgiri, "NST/1145", date!(2027 - 06 - 28), 59_000),
    ];
    for (n, (supplier, bill, on, rupees)) in payments.into_iter().enumerate() {
        let mut party = dr(supplier, rupees);
        party.bills = vec![BillAllocation {
            kind: BillRefKind::Against,
            name: bill.to_owned(),
            due_date: None,
            credit_days: None,
            amount: party.amount,
        }]
        .into();
        let paid = voucher(
            first + u64::try_from(n).unwrap(),
            BaseVoucherKind::Payment,
            on,
            vec![party, cr(cash, rupees)],
        );
        run(&mut api, Command::PostVoucher(paid));
    }
    api
}

/// The sample company with the payment answers of GSTR-3B for November 2026 saved as the mock's
/// `gst.gstr3b-payment-answers` shows them (round s70): the credit ledger's opening balance
/// (IGST 5,000.00, CGST 200.00, SGST 100.00, cess 0.00), clauses (a), (b), (c), (e), (f) and the
/// Commissioner's order answered No, and clause (d) with cash paid 20,000.00 of output tax
/// 10,00,000.00 in the earlier months.
fn godavari_payment_answers_file(dir: &Path) -> Api {
    use ledgerly_api::{
        Gstr3bPaymentAnswers, Gstr3bTaxAmounts, Rule86bAnswers, Rule86bEarlierMonths,
    };
    let mut api = godavari_company_file(dir);
    let rupees = |r: i64| Paise::new(r * 100);
    let answers = Gstr3bPaymentAnswers {
        opening_credit: Some(Gstr3bTaxAmounts {
            integrated: rupees(5_000),
            central: rupees(200),
            state_ut: rupees(100),
            cess: Paise::ZERO,
        }),
        rule_86b: Rule86bAnswers {
            income_tax_over_one_lakh_two_years: Some(false),
            refund_over_one_lakh_clause_i: Some(false),
            refund_over_one_lakh_clause_ii: Some(false),
            earlier_months: Some(Rule86bEarlierMonths {
                cash_paid: rupees(20_000),
                output_tax: rupees(1_000_000),
            }),
            public_body: Some(false),
            removed_by_commissioner: Some(false),
            non_manufacturer_of_rule_31d_goods: Some(false),
        },
    };
    let period = ledgerly_core::Period::new(date!(2026 - 11 - 01), date!(2026 - 11 - 30)).unwrap();
    let saved = api
        .set_gstr3b_payment_answers(&gstin("27ZZZZZ0000Z1Z"), period, &answers)
        .unwrap();
    assert!(matches!(saved, ledgerly_core::Outcome::Value(())));
    api
}

/// The sample company plus two vouchers that leave the pickaxe's stock negative for a day: a
/// counter sale on 19 Nov (SI/0415's voucher copied) of 174 nos where 144 are on hand, so 30 nos
/// short, and a purchase on 20 Nov (the 15 Oct stock purchase copied) of 100 nos, so the item
/// closes positive. The stock engine cannot value the period at average cost, so closing stock is
/// provisional, as in the mock's `balance-sheet.provisional` (index.html:1582, `pick: -30`).
/// The books hold 150 bought and 6 sold before, so 144 are on hand.
fn godavari_short_stock_file(dir: &Path) -> Api {
    let path = ledgerly_sample::path_under(dir);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _removed = std::fs::remove_file(&path);
    let mut api = ledgerly_sample::create_allowing_negative_stock(&path, sample_clock()).unwrap();
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let pick = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Steel pickaxe"))
        .map(|i| i.id)
        .unwrap();
    let next_id = books.vouchers.keys().map(|k| k.0).max().unwrap() + 1;
    let copy = |number: &str, copied: &str, id: u64, on: Date, qty: i64, rate: i64| {
        let mut v = books
            .vouchers
            .values()
            .find(|v| v.number.as_deref() == Some(copied))
            .cloned()
            .unwrap();
        v.id = VoucherId(id);
        v.number = Some(number.to_owned().into());
        v.date = on;
        v.rare.supply_date = None;
        let party_bills = v
            .ledger_lines
            .iter()
            .find(|l| !l.bills.is_empty())
            .map(|l| l.bills.clone());
        v.ledger_lines = Box::default();
        v.gst = None;
        v.inventory_lines.retain(|l| l.item == pick);
        for line in &mut v.inventory_lines {
            let (q, amount) = (Decimal::from(qty), Paise::new(qty * rate * 100));
            line.qty = Qty(q);
            line.rate = Rate(Decimal::from(rate));
            line.amount = amount;
            for g in &mut line.godowns {
                g.qty = Qty(q);
                g.amount = amount;
            }
        }
        match api.invoice_gst(&v) {
            Ok(ledgerly_core::Outcome::Value(built)) => {
                v.ledger_lines = built.ledger_lines.into();
                v.gst = Some(Box::new(built.stored));
                // A bill-wise party opens the bill for the whole party line.
                if let (Some(mut bills), Some(first)) = (party_bills, v.ledger_lines.first_mut()) {
                    for b in &mut bills {
                        number.clone_into(&mut b.name);
                        b.amount = first.amount;
                    }
                    first.bills = bills;
                }
            }
            other => panic!("the engine did not build the invoice: {other:?}"),
        }
        v
    };
    let sale = copy(
        "SI/0416",
        "SI/0415",
        next_id,
        date!(2026 - 11 - 19),
        174,
        640,
    );
    let purchase = copy(
        "PB/0146",
        "PB/0125",
        next_id + 1,
        date!(2026 - 11 - 20),
        100,
        470,
    );
    run(&mut api, Command::PostVoucher(sale));
    run(&mut api, Command::PostVoucher(purchase));
    api
}

/// [`Fixture::GodavariGodowns`]: the sample company, the godown Store Room, the stock item "Drip
/// kit, 1 acre" (set, HSN 8424, GST 18 per cent) and PB/0146 of 20 Nov, a copy of PB/0125 (Rupa)
/// with one line: 12 sets at 5,400.00 = 64,800.00, all to the Store Room.
fn godavari_godowns_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let store =
        ledgerly_core::GodownId(books.masters.godowns.keys().map(|k| k.0).max().unwrap() + 1);
    run(
        &mut api,
        Command::CreateGodown(ledgerly_model::Godown {
            id: store,
            name: "Store Room".to_owned(),
            parent: None,
            tally: None,
            gst_place: None,
        }),
    );
    let template = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .cloned()
        .unwrap();
    let set = books
        .masters
        .units
        .values()
        .find(|u| u.symbol == "set")
        .map(|u| u.id)
        .unwrap();
    let kit_id = StockItemId(books.masters.stock_items.keys().map(|k| k.0).max().unwrap() + 1);
    let mut kit = template;
    kit.id = kit_id;
    "Drip kit, 1 acre".clone_into(&mut kit.name);
    kit.aliases = Vec::new();
    kit.unit = set;
    kit.gst_history = vec![ledgerly_model::GstHistory {
        effective_from: date!(2026 - 04 - 01),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
    }];
    kit.opening = Vec::new();
    run(&mut api, Command::CreateStockItem(kit));
    let mut v = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("PB/0125"))
        .cloned()
        .unwrap();
    v.id = VoucherId(books.vouchers.keys().map(|k| k.0).max().unwrap() + 1);
    v.number = Some("PB/0146".to_owned().into());
    v.reference = Some("RP/5466".into());
    v.date = date!(2026 - 11 - 20);
    v.rare.supply_date = None;
    let party_bills = v
        .ledger_lines
        .iter()
        .find(|l| !l.bills.is_empty())
        .map(|l| l.bills.clone());
    v.ledger_lines = Box::default();
    v.gst = None;
    v.inventory_lines.truncate(1);
    for line in &mut v.inventory_lines {
        // provenance: derived, 12 x 5,400.00 = 64,800.00.
        let amount = Paise::new(12 * 5_400 * 100);
        line.item = kit_id;
        line.unit = set;
        line.qty = Qty(Decimal::from(12));
        line.rate = Rate(Decimal::from(5_400));
        line.discount_percent = None;
        line.amount = amount;
        line.godowns = vec![ledgerly_model::GodownAllocation {
            godown: store,
            batch: None,
            qty: Qty(Decimal::from(12)),
            amount,
        }];
    }
    match api.invoice_gst(&v) {
        Ok(ledgerly_core::Outcome::Value(built)) => {
            v.ledger_lines = built.ledger_lines.into();
            v.gst = Some(Box::new(built.stored));
            if let (Some(mut bills), Some(first)) = (party_bills, v.ledger_lines.first_mut()) {
                for b in &mut bills {
                    "RP/5466".clone_into(&mut b.name);
                    b.amount = first.amount;
                }
                first.bills = bills;
            }
        }
        other => panic!("the engine did not build the invoice: {other:?}"),
    }
    run(&mut api, Command::PostVoucher(v));
    api
}

/// [`Fixture::GodavariFactory`]: [`godavari_godowns_file`] with the unit kg (3 decimals, UQC
/// KGS), the stock item "Lateral offcut" in kg (a copy of the sprayer with no opening stock), the
/// ledger "Manufacturing wages" (a copy of Freight inward) and the kit's BOM Standard.
fn godavari_factory_file(dir: &Path) -> Api {
    let mut api = godavari_godowns_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let kg = ledgerly_core::UnitId(books.masters.units.keys().map(|u| u.0).max().unwrap() + 1);
    run(
        &mut api,
        Command::CreateUnit(ledgerly_model::Unit {
            id: kg,
            symbol: "kg".to_owned(),
            formal_name: "Kilograms".to_owned(),
            decimals: 3,
            kind: ledgerly_model::UnitKind::Simple,
            uqc: Some("KGS".to_owned()),
            tally: None,
        }),
    );
    let named = |name: &str| {
        books
            .masters
            .stock_items
            .values()
            .find(|i| i.name.starts_with(name))
            .cloned()
            .unwrap()
    };
    let offcut_id = StockItemId(books.masters.stock_items.keys().map(|k| k.0).max().unwrap() + 1);
    let mut offcut = named("Hand sprayer");
    offcut.id = offcut_id;
    "Lateral offcut".clone_into(&mut offcut.name);
    offcut.aliases = Vec::new();
    offcut.unit = kg;
    offcut.opening = Vec::new();
    run(&mut api, Command::CreateStockItem(offcut));
    let mut wages = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Freight inward")
        .cloned()
        .unwrap();
    wages.id =
        ledgerly_core::LedgerId(books.masters.ledgers.keys().map(|l| l.0).max().unwrap() + 1);
    "Manufacturing wages".clone_into(&mut wages.name);
    wages.aliases = Vec::new();
    run(&mut api, Command::CreateLedger(wages));
    let main = books
        .masters
        .godowns
        .values()
        .find(|g| g.name == "Main Location")
        .map(|g| g.id)
        .unwrap();
    let line = |item, qty: i64, kind| ledgerly_model::BomLine {
        item,
        godown: main,
        qty: Qty(Decimal::from(qty)),
        kind,
    };
    let mut kit = named("Drip kit");
    kit.boms = vec![ledgerly_model::Bom {
        name: "Standard".to_owned(),
        unit_of_manufacture: Qty(Decimal::ONE),
        lines: vec![
            line(
                named("Drip lateral").id,
                2,
                ledgerly_model::BomLineKind::Component,
            ),
            line(
                named("Brass nozzle").id,
                4,
                ledgerly_model::BomLineKind::Component,
            ),
            line(
                offcut_id,
                1,
                ledgerly_model::BomLineKind::Scrap {
                    cost_percent: Rate(Decimal::from(5)),
                },
            ),
        ],
    }];
    run(&mut api, Command::AlterStockItem(kit));
    api
}

/// The manufacturing journal (Ctrl+H on the stock journal) of `qty` drip kits into the Main
/// Location, the lateral at 3,120.00 and the nozzle set at 395.00, and `wages` of Manufacturing
/// wages. The waits let the engine fill the BOM before Enter moves to the components' rates.
fn manufacture(shot: Shot, qty: &'static str, wages: &'static str) -> Shot {
    let enter = (Key::Enter, NONE);
    shot.wait(10)
        .press(&[(Key::H, Modifiers::COMMAND)])
        .wait(5)
        .type_text("Drip kit")
        .press(&[enter, enter])
        .type_text("Main")
        .press(&[enter])
        .type_text(qty)
        .wait(30)
        .press(&[enter])
        .type_text("3120.00")
        .press(&[enter])
        .type_text("395.00")
        .press(&[enter])
        .type_text("Manufacturing")
        .press(&[enter])
        .type_text(wages)
        .press(&[enter])
        .wait(40)
}

/// [`Fixture::GodavariStockAlter`] and [`Fixture::GodavariStockAlterRate`] (round s53):
/// [`godavari_factory_file`] with four stock journals of 21 Nov 2026, built by the stock journal
/// screen's own draft and numbered by the engine (the bare counter the sample's type takes):
///
/// 1. 2 rolls of lateral moved from the Main Location to the Store Room at 3,120.00;
/// 2. the kit made by hand (the mock's `stock-journal.alter-godowns` / `-alter-alloc-rate`): the
///    lateral taken from the Main Location (1 roll, 3,120.00) and the Store Room (1 roll at the
///    line's rate, or with `own_rate` 2 rolls at 3,000.00 = 6,000.00), 4 nozzle sets at 395.00 =
///    1,580.00, 1 kit into the Main Location at 7,820.00;
/// 3. a manufacturing journal worked out by the engine (the mock's `stock-journal.alter-mfg`):
///    4 rolls at 3,120.00 and 8 nozzle sets at 395.00 consumed, 2 kits made and 2 kg of offcut as
///    scrap at 5% of the cost;
/// 4. the same with Manufacturing wages of 800.00 as an additional cost (the mock's
///    `stock-journal.alter-mfg-additional`).
fn godavari_stock_alter_file(dir: &Path, own_rate: bool) -> Api {
    use ledgerly_app::screens::stock_journal::{JournalRow, StockJournalScreen};
    let mut api = godavari_factory_file(dir);
    let fy = ledgerly_core::FinancialYear::april(2026).unwrap();
    let books_of = |api: &Api| match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let row = |books: &ledgerly_model::Books, item: &str, godown: &str, qty: &str, rate: &str| {
        let item = books
            .masters
            .stock_items
            .values()
            .find(|i| i.name.starts_with(item))
            .unwrap();
        let godown = books
            .masters
            .godowns
            .values()
            .find(|g| g.name == godown)
            .unwrap();
        JournalRow {
            item: Some(item.id),
            item_text: item.name.clone(),
            godown: Some(godown.id),
            godown_text: godown.name.clone(),
            qty_text: qty.to_owned(),
            rate_text: rate.to_owned(),
            ..JournalRow::default()
        }
    };
    let screen = |books: &ledgerly_model::Books| match StockJournalScreen::open(
        books,
        fy,
        date!(2026 - 11 - 21),
    ) {
        Ok(ledgerly_core::Outcome::Value(s)) => s,
        other => panic!("no stock journal screen: {other:?}"),
    };
    // 1. The transfer that puts 2 rolls in the Store Room.
    let books = books_of(&api);
    let mut s = screen(&books);
    s.draft.source[0] = row(&books, "Drip lateral", "Main Location", "2", "3120");
    s.draft.destination[0] = row(&books, "Drip lateral", "Store Room", "2", "3120");
    s.draft.narration.push_str("Laterals to the store room");
    s.draft.keep_tails();
    run(
        &mut api,
        Command::PostVoucher(s.draft.build(&books.masters, fy).unwrap()),
    );
    // 2. The kit made by hand, its lateral line on two godowns.
    let books = books_of(&api);
    let mut s = screen(&books);
    s.draft.source[0] = row(&books, "Drip lateral", "Main Location", "1", "3120");
    s.draft
        .source
        .push(row(&books, "Brass nozzle", "Main Location", "4", "395"));
    s.draft.destination[0] = row(&books, "Drip kit", "Main Location", "1", "7820");
    s.draft.narration.push_str("Kit assembled for Sangli");
    s.draft.keep_tails();
    let mut v = s.draft.build(&books.masters, fy).unwrap();
    let store = books
        .masters
        .godowns
        .values()
        .find(|g| g.name == "Store Room")
        .unwrap()
        .id;
    let mut lines = v.inventory_lines.to_vec();
    // provenance: derived. Main Location 1 x 3,120.00 = 312000 paise; the Store Room 1 x
    // 3,120.00 = 312000 paise, or 2 x 3,000.00 = 600000 paise at its own rate.
    let (room_qty, room_amount) = if own_rate { (2, 600_000) } else { (1, 312_000) };
    let main = lines[0].godowns[0];
    let mut room = main;
    room.godown = store;
    room.qty = ledgerly_core::Qty(Decimal::from(room_qty));
    room.amount = ledgerly_core::Paise::new(room_amount);
    lines[0].qty = ledgerly_core::Qty(Decimal::from(1 + room_qty));
    lines[0].amount = ledgerly_core::Paise::new(312_000 + room_amount);
    lines[0].godowns = vec![main, room];
    v.inventory_lines = lines.into();
    run(&mut api, Command::PostVoucher(v));
    // 3 and 4. The manufacturing journals, worked out by the engine.
    for wages in [None, Some(80_000)] {
        let books = books_of(&api);
        let mut s = screen(&books);
        s.draft.source[0] = row(&books, "Drip lateral", "Main Location", "4", "3120");
        s.draft
            .source
            .push(row(&books, "Brass nozzle", "Main Location", "8", "395"));
        s.draft.destination[0] = row(&books, "Drip kit", "Main Location", "2", "0");
        s.draft
            .destination
            .push(row(&books, "Lateral offcut", "Main Location", "2", "0"));
        s.draft.narration.push_str("Two kits by BOM Standard");
        s.draft.keep_tails();
        let mut v = s.draft.build(&books.masters, fy).unwrap();
        let mut lines = v.inventory_lines.to_vec();
        let scrap = lines.len() - 1;
        lines[scrap].refs.cost_allocation = Some(Rate(Decimal::from(5)));
        v.inventory_lines = lines.into();
        if let Some(paise) = wages {
            let ledger = books
                .masters
                .ledgers
                .values()
                .find(|l| l.name == "Manufacturing wages")
                .unwrap()
                .id;
            v.rare.additional_costs = vec![ledgerly_model::AdditionalCost {
                ledger,
                amount: ledgerly_core::Paise::new(paise),
            }]
            .into();
        }
        let worked = match api.manufacture(&v) {
            Ok(ledgerly_core::Outcome::Value(m)) => m.voucher,
            other => panic!("the engine did not work the journal out: {other:?}"),
        };
        run(&mut api, Command::PostVoucher(worked));
    }
    api
}

/// [`Fixture::GodavariCostPaid`] (round s53): the cost centres sample with a second cost
/// category, Projects, and its centre Ozar pump house, and PY/0319 of 20 Nov 2026: Freight
/// inward 6,500.00 paid from Saptagiri Commercial Bank A/c by NEFT, allocated in parallel to
/// Primary Cost Category (Pune 4,000.00, Nashik 2,500.00) and Projects (Ozar pump house
/// 6,500.00). The mock's `payment.alter-cost-categories`.
fn godavari_cost_paid_file(dir: &Path) -> Api {
    let path = dir.join("snapshot-cost-paid.ledgerly");
    let _removed = std::fs::remove_file(&path);
    let mut api =
        ledgerly_sample::cost_centres::create_with_cost_centres(&path, sample_clock()).unwrap();
    let projects = ledgerly_core::CostCategoryId(902);
    let ozar = ledgerly_core::CostCentreId(912);
    run(
        &mut api,
        Command::CreateCostCategory(ledgerly_model::CostCategory {
            id: projects,
            name: "Projects".to_owned(),
        }),
    );
    run(
        &mut api,
        Command::CreateCostCentre(ledgerly_model::CostCentre {
            id: ozar,
            name: "Ozar pump house".to_owned(),
            category: projects,
            parent: None,
        }),
    );
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let ledger = |name: &str| {
        books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == name)
            .unwrap()
            .id
    };
    let centre = |name: &str| {
        books
            .masters
            .cost_centres
            .values()
            .find(|c| c.name == name)
            .unwrap()
    };
    let part = |name: &str, rupees: i64| {
        let c = centre(name);
        ledgerly_model::CostAllocation {
            category: c.category,
            centre: c.id,
            amount: ledgerly_core::Paise::new(rupees * 100),
        }
    };
    let type_id = books
        .masters
        .voucher_types
        .values()
        .find(|t| t.base == ledgerly_model::BaseVoucherKind::Payment)
        .unwrap()
        .id;
    let freight = LedgerLine {
        ledger: ledger("Freight inward"),
        amount: ledgerly_core::SignedAmount::dr(ledgerly_core::Paise::new(650_000)),
        bills: Vec::new().into(),
        cost: vec![
            part("Pune", 4_000),
            part("Nashik", 2_500),
            part("Ozar pump house", 6_500),
        ]
        .into(),
        rare: ledgerly_model::LineRare::new(),
    };
    let bank = LedgerLine {
        ledger: ledger("Saptagiri Commercial Bank A/c"),
        amount: ledgerly_core::SignedAmount::cr(ledgerly_core::Paise::new(650_000)),
        bills: Vec::new().into(),
        cost: Vec::new().into(),
        rare: ledgerly_model::LineRareFields {
            bank: Some(ledgerly_model::BankAllocation {
                instrument: ledgerly_model::InstrumentKind::Neft,
                instrument_number: None,
                instrument_date: None,
                bank_date: None,
                favouring: None,
            }),
            ..ledgerly_model::LineRareFields::EMPTY
        }
        .into(),
    };
    let v = Voucher {
        id: VoucherId(books.vouchers.keys().map(|k| k.0).max().unwrap() + 1),
        type_id,
        number: None,
        rare: ledgerly_model::VoucherRare::new(),
        date: date!(2026 - 11 - 20),
        status: ledgerly_model::VoucherStatus::Regular,
        mode: ledgerly_model::VoucherMode::AsVoucher,
        party: None,
        place_of_supply: None,
        reverse_charge: false,
        reference: None,
        reference_date: None,
        narration: "Freight, Vardhaman Logistics, LR 4471".to_owned().into(),
        ledger_lines: vec![freight, bank].into(),
        inventory_lines: Vec::new().into(),
        gst: None,
        tally: None,
    };
    run(&mut api, Command::PostVoucher(v));
    api
}

/// [`Fixture::GodavariNotes`]: [`godavari_godowns_file`] with DlvN/0001 (Kisan Seva Kendra, 4
/// sets of the drip kit at 7,200.00 from the Store Room) and RN/0001 (Rupa Polymers, 6 sets at
/// 5,400.00 into the Store Room), both of 21 Nov, built by the note screen's own draft.
fn godavari_notes_file(dir: &Path) -> Api {
    use ledgerly_app::screens::stock_note::{NoteKind, NoteRow, StockNoteScreen};
    let mut api = godavari_godowns_file(dir);
    let fy = ledgerly_core::FinancialYear::april(2026).unwrap();
    for (kind, party, number, qty, rate) in [
        (
            NoteKind::DeliveryNote,
            "Kisan Seva Kendra",
            "DlvN/0001",
            "4",
            "7200",
        ),
        (
            NoteKind::ReceiptNote,
            "Rupa Polymers",
            "RN/0001",
            "6",
            "5400",
        ),
    ] {
        let books = match api.books() {
            Ok(ledgerly_core::Outcome::Value(b)) => b,
            other => panic!("no books: {other:?}"),
        };
        let mut note = match StockNoteScreen::open(&books, kind, fy, date!(2026 - 11 - 21)) {
            Ok(ledgerly_core::Outcome::Value(s)) => s,
            other => panic!("no note screen: {other:?}"),
        };
        let party = books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == party)
            .unwrap();
        note.draft.party = Some(party.id);
        note.draft.party_text.clone_from(&party.name);
        let kit = books
            .masters
            .stock_items
            .values()
            .find(|i| i.name == "Drip kit, 1 acre")
            .unwrap();
        let store = books
            .masters
            .godowns
            .values()
            .find(|g| g.name == "Store Room")
            .unwrap();
        note.draft.rows[0] = NoteRow {
            item: Some(kit.id),
            item_text: kit.name.clone(),
            tracking_text: number.to_owned(),
            godown: Some(store.id),
            godown_text: store.name.clone(),
            qty_text: qty.to_owned(),
            rate_text: rate.to_owned(),
            ..NoteRow::default()
        };
        let mut v = note.draft.build(&books.masters, fy).unwrap();
        v.id = VoucherId(books.vouchers.keys().map(|k| k.0).max().unwrap() + 1);
        v.number = Some(number.to_owned().into());
        run(&mut api, Command::PostVoucher(v));
    }
    api
}

/// [`Fixture::GodavariOrders`]: [`godavari_godowns_file`] with SO/0001 (Kisan Seva Kendra, 18 Nov,
/// 10 sets of the drip kit at 7,200.00, due 30 Nov), PO/0001 (Rupa Polymers, 18 Nov, 8 sets at
/// 5,400.00, due 28 Nov) and DlvN/0001 (Kisan Seva Kendra, 21 Nov, 4 sets from the Store Room
/// against SO/0001, no tracking number), built by the note screen's own draft.
fn godavari_orders_file(dir: &Path) -> Api {
    use ledgerly_app::screens::stock_note::{NOT_APPLICABLE, NoteKind, NoteRow, StockNoteScreen};
    let mut api = godavari_godowns_file(dir);
    let fy = ledgerly_core::FinancialYear::april(2026).unwrap();
    for (kind, on, party, number, order, due, qty, rate) in [
        (
            NoteKind::SalesOrder,
            date!(2026 - 11 - 18),
            "Kisan Seva Kendra",
            "SO/0001",
            "SO/0001",
            "30-11-2026",
            "10",
            "7200",
        ),
        (
            NoteKind::PurchaseOrder,
            date!(2026 - 11 - 18),
            "Rupa Polymers",
            "PO/0001",
            "PO/0001",
            "28-11-2026",
            "8",
            "5400",
        ),
        (
            NoteKind::DeliveryNote,
            date!(2026 - 11 - 21),
            "Kisan Seva Kendra",
            "DlvN/0001",
            "SO/0001",
            "",
            "4",
            "7200",
        ),
    ] {
        let books = match api.books() {
            Ok(ledgerly_core::Outcome::Value(b)) => b,
            other => panic!("no books: {other:?}"),
        };
        let mut note = match StockNoteScreen::open(&books, kind, fy, on) {
            Ok(ledgerly_core::Outcome::Value(s)) => s,
            other => panic!("no note screen: {other:?}"),
        };
        let party = books
            .masters
            .ledgers
            .values()
            .find(|l| l.name == party)
            .unwrap();
        note.draft.party = Some(party.id);
        note.draft.party_text.clone_from(&party.name);
        let kit = books
            .masters
            .stock_items
            .values()
            .find(|i| i.name == "Drip kit, 1 acre")
            .unwrap();
        let store = books
            .masters
            .godowns
            .values()
            .find(|g| g.name == "Store Room")
            .unwrap();
        let moves = !kind.is_order();
        note.draft.rows[0] = NoteRow {
            item: Some(kit.id),
            item_text: kit.name.clone(),
            tracking_text: NOT_APPLICABLE.to_owned(),
            order_text: order.to_owned(),
            due_text: due.to_owned(),
            godown: moves.then_some(store.id),
            godown_text: if moves {
                store.name.clone()
            } else {
                String::new()
            },
            qty_text: qty.to_owned(),
            rate_text: rate.to_owned(),
            ..NoteRow::default()
        };
        let mut v = note.draft.build(&books.masters, fy).unwrap();
        v.id = VoucherId(books.vouchers.keys().map(|k| k.0).max().unwrap() + 1);
        v.number = Some(number.to_owned().into());
        run(&mut api, Command::PostVoucher(v));
    }
    api
}

/// [`Fixture::GodavariPrices`] (round s25): the sample company with a stock group "Pumps and
/// sprayers" holding the hand sprayer and the pump; the Dealer lists from 1 Nov 2026 (the sprayer
/// at 1,420.00 below 10 and 1,400.00 less 2% from 10, the pump at 8,700.00), a Retail list for the
/// sprayer at 1,450.00, the nozzle set's standard selling prices 495.00 from 1 Apr and 505.00 from
/// 1 Nov and its standard cost 410.00 from 1 Apr, and Kisan Seva Kendra on the Dealer level. The mock's `PL_DEALER`, `price-list.*`,
/// `masters.party-price-level`, `masters.item-standard-price` and `sales-invoice.price-level`.
fn godavari_prices_file(dir: &Path) -> Api {
    use ledgerly_model::{PriceList, PriceSlab, StandardCost};
    let mut api = godavari_company_file(dir);
    run(
        &mut api,
        Command::CreateStockGroup(ledgerly_model::StockGroup {
            id: ledgerly_core::StockGroupId(0),
            name: "Pumps and sprayers".to_owned(),
            parent: None,
            ineligible_itc: None,
            tally: None,
        }),
    );
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let group = books
        .masters
        .stock_groups
        .values()
        .find(|g| g.name == "Pumps and sprayers")
        .unwrap()
        .id;
    let d = |s: &str| s.parse::<Decimal>().unwrap();
    let slab = |from: Option<&str>, less: Option<&str>, rate: &str, disc: Option<&str>| PriceSlab {
        from: from.map(|q| Qty(d(q))),
        less_than: less.map(|q| Qty(d(q))),
        rate: Rate(d(rate)),
        discount_percent: disc.map(|r| Rate(d(r))),
    };
    let item = |name: &str| {
        books
            .masters
            .stock_items
            .values()
            .find(|i| i.name == name)
            .unwrap()
            .clone()
    };
    let nov = date!(2026 - 11 - 01);
    let mut sprayer = item("Hand sprayer 16 L");
    sprayer.group = Some(group);
    sprayer.prices = vec![
        PriceList {
            level: "Dealer".to_owned(),
            applicable_from: nov,
            slabs: vec![
                slab(None, Some("10"), "1420.00", None),
                slab(Some("10"), None, "1400.00", Some("2")),
            ],
        },
        PriceList {
            level: "Retail".to_owned(),
            applicable_from: nov,
            slabs: vec![slab(None, None, "1450.00", None)],
        },
    ];
    run(&mut api, Command::AlterStockItem(sprayer));
    let mut pump = item("Monoblock pump 1 HP");
    pump.group = Some(group);
    pump.prices = vec![PriceList {
        level: "Dealer".to_owned(),
        applicable_from: nov,
        slabs: vec![slab(None, None, "8700.00", None)],
    }];
    run(&mut api, Command::AlterStockItem(pump));
    let mut nozzle = item("Brass nozzle set (6 pc)");
    nozzle.standard_prices = vec![
        StandardCost {
            from: date!(2026 - 04 - 01),
            rate: Rate(d("495.00")),
        },
        StandardCost {
            from: nov,
            rate: Rate(d("505.00")),
        },
    ];
    // The mock's Standard Cost row (its valuation stays average cost, so no figure uses it).
    nozzle.standard_costs = vec![StandardCost {
        from: date!(2026 - 04 - 01),
        rate: Rate(d("410.00")),
    }];
    run(&mut api, Command::AlterStockItem(nozzle));
    let mut ksk = books
        .masters
        .ledgers
        .values()
        .find(|l| l.name == "Kisan Seva Kendra")
        .unwrap()
        .clone();
    ksk.party.as_mut().unwrap().price_level = Some("Dealer".to_owned());
    run(&mut api, Command::AlterLedger(ksk));
    api
}

/// [`Fixture::GodavariPricedVoucher`]: [`godavari_prices_file`] with SI/0412 altered to the Dealer
/// price level, as a sales invoice saved with that level keeps it.
fn godavari_priced_voucher_file(dir: &Path) -> Api {
    let mut api = godavari_prices_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let mut voucher = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("SI/0412"))
        .unwrap()
        .clone();
    voucher.rare.price_level = Some("Dealer".into());
    run(&mut api, Command::AlterVoucher(voucher));
    api
}

/// [`Fixture::GodavariBatches`]: the sample company, the stock item "Drip kit, 1 acre" (set, HSN
/// 8424, GST 18 per cent) kept in batches with the date of manufacturing, its batches KIT-2610
/// (mfg 15 Oct 2026) and KIT-2611 (mfg 12 Nov 2026), and PB/0146 of 20 Nov, a copy of PB/0125
/// (Rupa) with one line: 12 sets at 5,400.00 = 64,800.00, 5 of KIT-2610 and 7 of KIT-2611.
fn godavari_batches_file(dir: &Path) -> Api {
    let mut api = godavari_company_file(dir);
    let books = match api.books() {
        Ok(ledgerly_core::Outcome::Value(b)) => b,
        other => panic!("no books: {other:?}"),
    };
    let main = *books.masters.godowns.keys().next().unwrap();
    let template = books
        .masters
        .stock_items
        .values()
        .find(|i| i.name.starts_with("Hand sprayer"))
        .cloned()
        .unwrap();
    let set = books
        .masters
        .units
        .values()
        .find(|u| u.symbol == "set")
        .map(|u| u.id)
        .unwrap();
    let kit_id = StockItemId(books.masters.stock_items.keys().map(|k| k.0).max().unwrap() + 1);
    let mut kit = template;
    kit.id = kit_id;
    "Drip kit, 1 acre".clone_into(&mut kit.name);
    kit.aliases = Vec::new();
    kit.unit = set;
    kit.batches_enabled = true;
    kit.track_mfg_date = true;
    kit.use_expiry_dates = false;
    kit.gst_history = vec![ledgerly_model::GstHistory {
        effective_from: date!(2026 - 04 - 01),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
    }];
    kit.opening = Vec::new();
    run(&mut api, Command::CreateStockItem(kit));
    let first = books.masters.batches.keys().map(|k| k.0).max().unwrap_or(0) + 1;
    let batches = [
        (
            ledgerly_core::BatchId(first),
            "KIT-2610",
            date!(2026 - 10 - 15),
            5,
        ),
        (
            ledgerly_core::BatchId(first + 1),
            "KIT-2611",
            date!(2026 - 11 - 12),
            7,
        ),
    ];
    for (id, name, mfg, _) in batches {
        run(
            &mut api,
            Command::CreateBatch(ledgerly_model::Batch {
                id,
                item: kit_id,
                name: name.to_owned(),
                mfg: Some(mfg),
                expiry: None,
            }),
        );
    }
    let mut v = books
        .vouchers
        .values()
        .find(|v| v.number.as_deref() == Some("PB/0125"))
        .cloned()
        .unwrap();
    v.id = VoucherId(books.vouchers.keys().map(|k| k.0).max().unwrap() + 1);
    v.number = Some("PB/0146".to_owned().into());
    v.reference = Some("RP/5466".into());
    v.date = date!(2026 - 11 - 20);
    v.rare.supply_date = None;
    let party_bills = v
        .ledger_lines
        .iter()
        .find(|l| !l.bills.is_empty())
        .map(|l| l.bills.clone());
    v.ledger_lines = Box::default();
    v.gst = None;
    v.inventory_lines.truncate(1);
    for line in &mut v.inventory_lines {
        // provenance: derived, 12 x 5,400.00 = 64,800.00; 5 x 5,400.00 = 27,000.00 and
        // 7 x 5,400.00 = 37,800.00, which add up to it.
        line.item = kit_id;
        line.unit = set;
        line.qty = Qty(Decimal::from(12));
        line.rate = Rate(Decimal::from(5_400));
        line.discount_percent = None;
        line.amount = Paise::new(12 * 5_400 * 100);
        line.godowns = batches
            .iter()
            .map(|(id, _, _, qty)| ledgerly_model::GodownAllocation {
                godown: main,
                batch: Some(*id),
                qty: Qty(Decimal::from(*qty)),
                amount: Paise::new(qty * 5_400 * 100),
            })
            .collect();
    }
    match api.invoice_gst(&v) {
        Ok(ledgerly_core::Outcome::Value(built)) => {
            v.ledger_lines = built.ledger_lines.into();
            v.gst = Some(Box::new(built.stored));
            if let (Some(mut bills), Some(first)) = (party_bills, v.ledger_lines.first_mut()) {
                for b in &mut bills {
                    "RP/5466".clone_into(&mut b.name);
                    b.amount = first.amount;
                }
                first.bills = bills;
            }
        }
        other => panic!("the engine did not build the invoice: {other:?}"),
    }
    run(&mut api, Command::PostVoucher(v));
    api
}

/// One line of an item invoice in a company with more than one godown: the item, Enter opens
/// Stock Item Allocations, `godown` and `qty` in its first row, Enter on the empty second row
/// ends the list, then the rate and Enter to the next line.
fn godown_line(
    shot: Shot,
    item: &'static str,
    godown: &'static str,
    qty: &'static str,
    rate: &'static str,
) -> Shot {
    let enter = (Key::Enter, NONE);
    shot.type_text(item)
        .press(&[enter])
        .type_text(godown)
        .press(&[enter])
        .type_text(qty)
        .press(&[enter, enter])
        .type_text(rate)
        .press(&[enter])
}

/// Types one stock journal line: the item, its godown, the quantity and the rate, each closed by
/// Enter (the stock journal screen asks the godown when the company has more than one).
fn journal_line(
    shot: Shot,
    item: &'static str,
    godown: &'static str,
    qty: &'static str,
    rate: &'static str,
) -> Shot {
    let enter = (Key::Enter, NONE);
    shot.type_text(item)
        .press(&[enter])
        .type_text(godown)
        .press(&[enter])
        .type_text(qty)
        .press(&[enter])
        .type_text(rate)
        .press(&[enter])
}

/// One line of a delivery note, receipt note or rejection: the item, then Enter on the tracking
/// box (which holds the note's own number or the first of the list, unless `tracking` is
/// typed), the godown, the quantity and the rate.
fn note_line(
    shot: Shot,
    item: &'static str,
    tracking: &'static str,
    godown: &'static str,
    qty: &'static str,
    rate: &'static str,
) -> Shot {
    let enter = (Key::Enter, NONE);
    let mut s = shot.type_text(item).press(&[enter]).wait(20);
    if !tracking.is_empty() {
        s = s.type_text(tracking);
    }
    s.press(&[enter])
        .type_text(godown)
        .press(&[enter])
        .type_text(qty)
        .press(&[enter])
        .type_text(rate)
        .press(&[enter])
}

/// The sales order outstandings (palette) with SO/0001's pre-close panel open (its one row, the
/// cursor's from the start): Alt+W, Alt+W again
/// (Set Quantity, the Nett Balance 6), the quantity changed to 2 and the reason typed.
fn preclose_panel(shot: Shot) -> Shot {
    shot.query("Sales order outstandings")
        .then(&[(Key::Enter, NONE)])
        .wait(20)
        .press(&[(Key::W, Modifiers::ALT)])
        .wait(5)
        .press(&[(Key::W, Modifiers::ALT)])
        .wait(5)
        .press(&[(Key::End, NONE), (Key::Backspace, NONE)])
        .type_text("2")
        .press(&[(Key::Tab, NONE)])
        .type_text("Season over")
        .wait(5)
}

/// SO/0001 opened from the day book of 18 Nov (F2 already pressed), its pre-close form open with
/// Alt+W and filled: the Reason, then Tab and the Closed on date 21 Nov.
fn preclose_order(shot: Shot) -> Shot {
    shot.then(&[SELECT_ALL])
        .type_text("18-11-2026")
        .press(&[(Key::Enter, NONE)])
        .wait(20)
        .seek("Kisan Seva Kendra")
        .press(&[(Key::Enter, Modifiers::COMMAND)])
        .wait(20)
        .expect("SO/0001", None)
        .press(&[(Key::W, Modifiers::ALT)])
        .wait(5)
        .type_text("Customer closed the season")
        .press(&[(Key::Tab, NONE)])
        .type_text("21-11-2026")
        .wait(5)
}

/// One line of a sales or purchase order: the drip kit, Enter on the Order No. (the number the
/// engine predicts), the Due on date, the quantity and the rate.
fn order_line(shot: Shot, due: &'static str, qty: &'static str, rate: &'static str) -> Shot {
    let enter = (Key::Enter, NONE);
    shot.type_text("Drip kit")
        .press(&[enter])
        .wait(20)
        .press(&[enter])
        .type_text(due)
        .press(&[enter])
        .type_text(qty)
        .press(&[enter])
        .type_text(rate)
        .press(&[enter])
}

/// The clock the sample company is made on and the screens read: 21 Nov 2026, 10:00 IST.
fn sample_clock() -> Clock {
    let today = ledgerly_sample::today().unwrap();
    let at = today.with_hms(4, 30, 0).unwrap().assume_utc();
    Clock::Fixed(at)
}

/// The ledgers (ids 1 to 10), units and stock items every capture company starts with.
fn create_masters(api: &mut Api) {
    let mut bank = ledger(
        BANK,
        "Example Bank Current A/c",
        ReservedGroup::BankAccounts,
    );
    bank.bank = Some(BankDetails {
        account_number: "000123456789".to_owned(),
        ifsc: "EXMP0000001".to_owned(),
        bank_name: "Example Bank".to_owned(),
        branch: "Main".to_owned(),
    });
    let mut sales = ledger(SALES, "Sales", ReservedGroup::SalesAccounts);
    sales.gst = Some(GstClassification {
        hsn: Some(Hsn::parse("998313").unwrap()),
        taxability: Taxability::Taxable,
        rate_percent: Some(Rate(Decimal::from(18))),
        nature: None,
        reverse_charge: false,
    });
    // Sample Buyer is bill-wise with 30 credit days, so its detail has an Open bills card.
    let mut sample_buyer = buyer(BUYER, "Sample Buyer Pvt Ltd", "27FGHIJ5678K1Z", 27);
    sample_buyer.bill_wise = Some(BillWiseConfig {
        default_credit_days: Some(30),
    });
    for l in [
        ledger(CASH, "Cash", ReservedGroup::CashInHand),
        ledger(CAPITAL, "Capital", ReservedGroup::CapitalAccount),
        bank,
        sample_buyer,
        buyer(OTHER_BUYER, "Other State Buyer", "29RSTUV3456W1Z", 29),
        sales,
        tax(CGST, "Output CGST", TaxLedgerKind::Cgst),
        tax(SGST, "Output SGST", TaxLedgerKind::Sgst),
        tax(IGST, "Output IGST", TaxLedgerKind::Igst),
        ledger(RENT, "Rent", ReservedGroup::IndirectExpenses),
    ] {
        run(api, Command::CreateLedger(l));
    }
    // Two stock items with no opening stock and no movement, so no other screen's figures move:
    // the items list shows the engine's 0 quantities and 0.00 values, one item without an HSN.
    for u in [unit(COIL, "coil", "Coils"), unit(NOS, "nos", "Numbers")] {
        run(api, Command::CreateUnit(u));
    }
    let mut pipe = stock_item(1, "HDPE pipe coil 32 mm", COIL, 18);
    pipe.hsn = Some(Hsn::parse("3917").unwrap());
    for it in [pipe, stock_item(2, "Steel pickaxe 2.5 kg", NOS, 5)] {
        run(api, Command::CreateStockItem(it));
    }
}

/// Fictional Traders' November vouchers.
fn post_november(api: &mut Api) {
    let journal = BaseVoucherKind::Journal;
    for v in [
        voucher(
            1,
            journal,
            date!(2026 - 11 - 02),
            vec![dr(BANK, 500_000), cr(CAPITAL, 500_000)],
        ),
        voucher(
            2,
            journal,
            date!(2026 - 11 - 03),
            vec![dr(CASH, 25_000), cr(BANK, 25_000)],
        ),
        sale(
            3,
            date!(2026 - 11 - 10),
            BUYER,
            27,
            vec![
                billed(dr(BUYER, 118_000), "SI-3", 30),
                cr(SALES, 100_000),
                cr(CGST, 9_000),
                cr(SGST, 9_000),
            ],
        ),
        sale(
            4,
            date!(2026 - 11 - 18),
            OTHER_BUYER,
            29,
            vec![dr(OTHER_BUYER, 59_000), cr(SALES, 50_000), cr(IGST, 9_000)],
        ),
        voucher(
            5,
            BaseVoucherKind::Payment,
            date!(2026 - 11 - 20),
            vec![dr(RENT, 25_000), cr(BANK, 25_000)],
        ),
    ] {
        run(api, Command::PostVoucher(v));
    }
}

/// A colour theme a shot is taken in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Theme {
    Light,
    Dark,
    Hc,
    /// The audit set (`audit_shots`): light theme, written to `<out>/audit/`. Its states have no
    /// mock state of the same id, so `design/compare.mjs` leaves the folder alone.
    Audit,
}

impl Theme {
    /// The shell's theme for this entry.
    fn kind(self) -> ThemeKind {
        match self {
            Theme::Light | Theme::Audit => ThemeKind::Light,
            Theme::Dark => ThemeKind::Dark,
            Theme::Hc => ThemeKind::HighContrast,
        }
    }

    /// The directory name of the theme, the same as in `design/mock-v2/captures/states/`.
    fn dir(self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
            Theme::Hc => "hc",
            Theme::Audit => "audit",
        }
    }
}

/// One screenshot: the mock state it matches, its theme, and the keys that reach it. The keys go in
/// after the return to Home, then an optional palette query, then the keys after the query.
#[derive(Clone)]
struct Shot {
    /// The mock state id (`design/mock-v2/states.json`), which also names the image.
    state: &'static str,
    theme: Theme,
    /// The language code the shell is set to for this entry (`en` unless [`Shot::lang`]).
    lang: &'static str,
    keys: Vec<(Key, Modifiers)>,
    query: Option<&'static str>,
    after: Vec<Inject>,
    /// The company file the shot is taken on.
    company: Fixture,
    /// The assistant is on for this shot (`release::set_ai_enabled`): the later-release design.
    ai: bool,
}

/// Frames the `setup.done` shot waits after its keys, so the background company file job can
/// finish.
const SETUP_SETTLE_FRAMES: u32 = 900;

/// Frames the `sales-invoice.saved` shot waits after Ctrl+A: the post goes through the worker and
/// the screen says "Saved." only when it answers (60 frames showed "Saving...").
const SAVE_SETTLE_FRAMES: u32 = 240;

/// One thing the harness sends after a shot's setup: a key press or typed text (the company setup
/// wizard's name and GSTIN fields need text).
#[derive(Clone, Copy)]
enum Inject {
    /// A key press (down and up).
    Key(Key, Modifiers),
    /// Text typed into the focused field.
    Text(&'static str),
    /// A primary click at the middle of the one widget with this accessible name (the name a
    /// screen reader is told), waited for up to [`REACH_FRAMES_MAX`] frames. A flow uses it for a
    /// widget no key reaches, so a change to the layout cannot move the click. Panics when no
    /// widget, or more than one, has the name.
    ClickNamed(&'static str),
    /// As `ClickNamed` for a row of a scrolling list: while no widget has the name, the wheel is
    /// turned one notch down over the widget named by the second string (a row that is on screen),
    /// until the row shows. The list is never scrolled by a fixed amount.
    ClickNamedScrolling(&'static str, &'static str),
    /// The wheel turned one notch down at a time over the widget named by the third string, as
    /// `ClickNamedScrolling` does, until as many widgets as the count have the first string's
    /// name; nothing is clicked. For a form whose lists share their option names (the TCS role
    /// form's two specified-person lists), where no one name picks the last list.
    ScrollUntilShown(&'static str, usize, &'static str),
    /// As `ClickNamedScrolling` for the option named by the second string inside the list named
    /// by the first (an AccessKit radio group named by its caption,
    /// [`ledgerly_app::ui::capture::find_named_in`]), the wheel turned over the widget named by
    /// the third: for a form whose lists share their option names (the TDS role form's "Yes" in
    /// the 2023-24 specified-person list, round s62).
    ClickNamedInScrolling(&'static str, &'static str, &'static str),
    /// As `ClickNamed`, near the left end of the widget, for one whose middle a popup covers.
    ClickNamedStart(&'static str),
    /// The wheel turned up over the widget with this name until the screen is at its top again
    /// (a form scrolled down by `ClickNamedScrolling`), then a pause for the scroll to settle.
    WheelToTop(&'static str),
    /// Nothing for this many frames, for an answer from the worker that the next input needs (the
    /// open bills of a bill-wise party arrive some frames after the amount's Enter).
    Wait(u32),
    /// Press J until the cursor row of the top screen is the one with this label
    /// ([`ledgerly_app::Screen::cursor_label`]). A flow picks a named row this way and never by a
    /// count of key presses, so a change to the row order cannot move a capture to another row.
    /// Panics when the row is not reached.
    Seek(&'static str),
    /// As `Seek`, pressing `key` with `modifiers` in place of J (a kind tab list that has no rows
    /// to walk, such as the masters kinds on Alt+Right).
    SeekBy(Key, Modifiers, &'static str),
    /// Writes a file and makes the next open-file dialog answer with it, since no native dialog
    /// can be driven here ([`ledgerly_app::ui::dialogs::script_open_file`]). The key that opens the
    /// dialog goes in after it.
    ScriptFile(ScriptedFile),
    /// Makes the next save dialog answer with a path (see [`SaveTarget`]).
    ScriptSave(SaveTarget),
    /// Holds the API worker from now on: every job asked after this stays queued until the shot
    /// ends. A flow takes it after its screen has loaded, so the next request (Ctrl+P on a
    /// report) stays "preparing" for the photograph (`profit-and-loss.print-busy`).
    HoldWorker,
    /// Holds every file job from now on ([`ledgerly_app::shell::hold_file_jobs`]): a company file
    /// opened after this stays opening until the shot ends (round s31, `start.opening`).
    HoldFiles,
    /// Takes the books from the shell, as if they were still being read: with the worker held,
    /// the shell's fetch of them never answers, so a form waits for its masters (s28,
    /// `sales-invoice.loading`). The company chip keeps the name and year of the company, as an
    /// open from the Start list leaves them (read from the file, `recent::open_and_name`).
    DropBooks,
    /// Takes the books and the lock date from the shell and leaves the company opening with no
    /// name known, as an open with no list to read the name from leaves it (`hand_over`): the
    /// skeleton company chip (s28, `home.loading-unnamed`). The shell then reads the books and
    /// the AI tier behind the hold, so with the assistant on the AI chip is a skeleton too
    /// (`ai.home.loading-unnamed`).
    OpenUnnamed,
    /// Changes the app's own state: what another computer does, as this one sees it (s30).
    App(fn(&mut ledgerly_app::AppCtx)),
    /// Puts the screen this builds (from the capture folder) on top of the active tab: a prepared
    /// state no key reaches the same way twice, such as a recovery key (drawn at random when the
    /// file is encrypted) shown as the mock's fixed one (S23).
    PushScreen(fn(&Path) -> Box<dyn ledgerly_app::Screen>),
    /// Panics unless the top screen is the expected one (see [`Expect`]). Every flow that drills
    /// or picks a row ends in one, so a capture of the wrong screen stops the run.
    Expect(Expect),
}

/// Where a flow's save dialog answers.
#[derive(Clone, Copy)]
enum SaveTarget {
    /// A new file in a folder that exists, so the write succeeds.
    Writable,
    /// A file in a folder that does not exist, so the write fails with the system's reason.
    MissingFolder,
    /// A new `.csv` file in a folder that exists (the reconciliation statement's export).
    WritableCsv,
    /// A new `.pdf` file in a folder that exists, named as the cheque books screen suggests for
    /// PY/0318 (the mock's `cheque-book.printed`).
    ChequePdf,
    /// A new `.txt` file in a folder that exists, named as the TDS screen suggests for the TDS
    /// sample's Form 140 of July to September 2026 (the mock's `tds.statement-written`).
    TdsStatement,
    /// A new `.txt` file in a folder that exists, named as the payroll screen suggests for the
    /// payroll sample's Form 138 of October to December 2026 (the mock's
    /// `payroll.form138-written`).
    Form138,
}

impl SaveTarget {
    /// The path under `dir` the dialog answers with.
    fn path(self, dir: &Path) -> PathBuf {
        let dir = dir.join(ledgerly_app::ui::capture::CAPTURE_DOCUMENTS);
        std::fs::create_dir_all(&dir).unwrap();
        match self {
            SaveTarget::Writable => {
                let path = dir.join("Profit and loss.pdf");
                let _removed = std::fs::remove_file(&path);
                path
            }
            SaveTarget::MissingFolder => dir.join("no-such-folder").join("Profit and loss.pdf"),
            SaveTarget::WritableCsv => {
                let path = dir.join("bank-reconciliation-statement.csv");
                let _removed = std::fs::remove_file(&path);
                path
            }
            SaveTarget::ChequePdf => {
                let path = dir.join("cheque-PY-0318.pdf");
                let _removed = std::fs::remove_file(&path);
                path
            }
            SaveTarget::TdsStatement => {
                let path = dir.join("140Q226.txt");
                let _removed = std::fs::remove_file(&path);
                path
            }
            SaveTarget::Form138 => {
                let path = dir.join("138Q326.txt");
                let _removed = std::fs::remove_file(&path);
                path
            }
        }
    }
}

/// The bulk-generation result of [`ScriptedFile::IrnBulkResult`]: the bulk tool's columns as
/// `ledgerly-api/src/einvoice_irn.rs` reads them, a fictional 64-character IRN for SI/0401 and
/// SI/0499, a number the sample does not use.
const IRN_BULK_RESULT: &str = "Document Type,Document No.,Document Date,Ack No.,Ack Date,IRN,Status\n\
INV,SI/0401,02/11/2026,112610000002401,2026-11-02 11:05:00,\
1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b7c8d9e0f1a2b,ACT\n\
INV,SI/0499,02/11/2026,112610000002402,2026-11-02 11:06:00,\
2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c2d3e4f5a6b7c8d9e0f1a2b3c,ACT\n";

/// A file a flow hands to the next open-file dialog.
#[derive(Clone, Copy)]
enum ScriptedFile {
    /// The sample's November statement with its printed closing balance 640.00 too high, so the
    /// file does not add up (the mock's `bank.import-error`).
    StatementThatDoesNotAdd,
    /// The sample's November 2B file with another company's GSTIN as its recipient, so the engine
    /// refuses it (the mock's `recon-error`).
    TwoBForAnotherGstin,
    /// The sample's November 2B file with one more record, SR/77 from a GTA in Gujarat marked
    /// reverse charge (the mock's `gst.recon-reverse-charge`).
    TwoBWithReverseChargeRecord,
    /// The fictional masters file of `tests/s22_import_file.rs`: two new ledgers and one whose
    /// group is in neither the company nor the file (the mock's `import.file-imported`).
    LedgersFromOldApp,
    /// A text file that is not XML (the mock's `import.file-error`).
    NotXml,
    /// The IRP's Generate IRN response for SI/0412 ([`sample_irn_response`]): the mock's
    /// `balance-sheet.voucher-irn-recorded`.
    IrnResponse,
    /// The same response with SI/0413 in its signed QR code: the mock's
    /// `balance-sheet.voucher-irn-refused`.
    IrnResponseForAnotherInvoice,
    /// A bulk-generation result file with two rows: SI/0401, which is in the books, and SI/0499,
    /// which is not (the mock's `einvoice.bulk-imported`). No signed QR code column: the bulk
    /// tool's file is read by its header names and the QR code is optional.
    IrnBulkResult,
    /// The fictional payment of `tests/s22_import_file.rs` (Hamali Charges paid in cash, GUID
    /// `g-app-pay-1`), for the mock's `import.file-transactions` and `import.file-overwritten`.
    VouchersFromOldApp,
}

impl ScriptedFile {
    /// Writes the file under `dir` and returns its path.
    fn write(self, dir: &Path) -> PathBuf {
        let dir = dir.join(ledgerly_app::ui::capture::CAPTURE_DOCUMENTS);
        std::fs::create_dir_all(&dir).unwrap();
        match self {
            ScriptedFile::StatementThatDoesNotAdd => {
                let sample = include_str!("../../ledgerly-sample/assets/saptagiri-nov-2026.mt940");
                // The file prints 8,23,305.50 and its lines add to exactly that; printing
                // 8,23,945.50 makes the printed figure 640.00 more than the lines give.
                let broken = sample.replace(":62F:C261120INR823305,50", ":62F:C261120INR823945,50");
                assert_ne!(
                    broken, sample,
                    "the sample statement no longer prints that closing"
                );
                let path = dir.join("saptagiri-nov-2026-cut.mt940");
                std::fs::write(&path, broken).unwrap();
                path
            }
            ScriptedFile::TwoBForAnotherGstin => {
                let sample = ledgerly_sample::GSTR2B_NOVEMBER;
                let other = sample.replace("27ZZZZZ0000Z1ZQ", "27ZZZZZ0105Z1ZK");
                assert_ne!(
                    other, sample,
                    "the sample 2B file no longer names the company"
                );
                let path = dir.join("gstr2b-nov-2026-other.json");
                std::fs::write(&path, other).unwrap();
                path
            }
            ScriptedFile::TwoBWithReverseChargeRecord => {
                let mut doc: serde_json::Value =
                    serde_json::from_str(ledgerly_sample::GSTR2B_NOVEMBER).unwrap();
                let ctin = format!(
                    "24ZZZZZ0005Z1Z{}",
                    gstin_check_character("24ZZZZZ0005Z1Z").unwrap()
                );
                doc["data"]["docdata"]["b2b"]
                    .as_array_mut()
                    .unwrap()
                    .push(serde_json::json!({
                        "ctin": ctin, "trdnm": "Sabarmati Roadways", "supprd": "112026",
                        "inv": [{"inum": "SR/77", "typ": "R", "dt": "12-11-2026", "val": 12600,
                                 "pos": "27", "rev": "Y", "itcavl": "Y",
                                 "items": [{"num": 1, "rt": 5, "txval": 12000, "igst": 600,
                                            "cgst": 0, "sgst": 0, "cess": 0}]}]
                    }));
                let path = dir.join("gstr2b-nov-2026-rcm.json");
                std::fs::write(&path, serde_json::to_string(&doc).unwrap()).unwrap();
                path
            }
            ScriptedFile::LedgersFromOldApp => {
                let path = dir.join("ledgers-from-old-app.xml");
                std::fs::write(&path, LEDGERS_FROM_OLD_APP).unwrap();
                path
            }
            ScriptedFile::IrnResponse => {
                let path = dir.join("irn-response-SI-0412.json");
                std::fs::write(&path, sample_irn_response(&dir, None)).unwrap();
                path
            }
            ScriptedFile::IrnResponseForAnotherInvoice => {
                let path = dir.join("irn-response-SI-0413.json");
                std::fs::write(&path, sample_irn_response(&dir, Some("SI/0413"))).unwrap();
                path
            }
            ScriptedFile::IrnBulkResult => {
                let path = dir.join("bulk-irn-result.csv");
                std::fs::write(&path, IRN_BULK_RESULT).unwrap();
                path
            }
            ScriptedFile::NotXml => {
                let path = dir.join("notes.xml");
                std::fs::write(&path, "this is not xml").unwrap();
                path
            }
            ScriptedFile::VouchersFromOldApp => {
                let path = dir.join("vouchers-from-old-app.xml");
                std::fs::write(&path, VOUCHERS_FROM_OLD_APP).unwrap();
                path
            }
        }
    }
}

/// The masters file of [`ScriptedFile::LedgersFromOldApp`], as in `tests/s22_import_file.rs`.
const LEDGERS_FROM_OLD_APP: &str = r#"<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA>
<REQUESTDESC><REPORTNAME>All Masters</REPORTNAME></REQUESTDESC><REQUESTDATA>
<TALLYMESSAGE><LEDGER NAME="Meena Fabrics" ACTION="Create"><NAME>Meena Fabrics</NAME><PARENT>Sundry Debtors</PARENT></LEDGER></TALLYMESSAGE>
<TALLYMESSAGE><LEDGER NAME="Hamali Charges" ACTION="Create"><NAME>Hamali Charges</NAME><PARENT>Indirect Expenses</PARENT></LEDGER></TALLYMESSAGE>
<TALLYMESSAGE><LEDGER NAME="Lost Ledger" ACTION="Create"><NAME>Lost Ledger</NAME><PARENT>No Such Group</PARENT></LEDGER></TALLYMESSAGE>
</REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"#;

/// The vouchers file of [`ScriptedFile::VouchersFromOldApp`], as `PAYMENT` in
/// `tests/s22_import_file.rs`; dated 25 Nov 2026, after the sample's lock.
const VOUCHERS_FROM_OLD_APP: &str = r#"<ENVELOPE><HEADER><TALLYREQUEST>Import Data</TALLYREQUEST></HEADER><BODY><IMPORTDATA>
<REQUESTDESC><REPORTNAME>Vouchers</REPORTNAME></REQUESTDESC><REQUESTDATA>
<TALLYMESSAGE><VOUCHER VCHTYPE="Payment" ACTION="Create"><DATE>20261125</DATE><GUID>g-app-pay-1</GUID><VOUCHERTYPENAME>Payment</VOUCHERTYPENAME>
<ALLLEDGERENTRIES.LIST><LEDGERNAME>Hamali Charges</LEDGERNAME><ISDEEMEDPOSITIVE>Yes</ISDEEMEDPOSITIVE><AMOUNT>-100.00</AMOUNT></ALLLEDGERENTRIES.LIST>
<ALLLEDGERENTRIES.LIST><LEDGERNAME>Cash</LEDGERNAME><ISDEEMEDPOSITIVE>No</ISDEEMEDPOSITIVE><AMOUNT>100.00</AMOUNT></ALLLEDGERENTRIES.LIST>
</VOUCHER></TALLYMESSAGE></REQUESTDATA></IMPORTDATA></BODY></ENVELOPE>"#;

/// What the screen a flow reached must be. The harness waits for it to settle, then panics with
/// what was shown instead.
#[derive(Clone, Copy)]
struct Expect {
    /// The title of the top screen (its breadcrumb).
    title: &'static str,
    /// The key bar name of the top screen, when the flow must also be in a given mode (the
    /// masters list names itself "Ledger" only while its form is open).
    key_bar: Option<&'static str>,
    /// The cursor row's label, when the screen has one.
    cursor: Option<&'static str>,
}

/// Frames a `Seek` or `Expect` waits for a worker-loaded screen before it gives up.
const REACH_FRAMES_MAX: u32 = 300;

/// Frames a list takes to settle after one notch of [`Inject::ClickNamedScrolling`].
const NOTCH_SETTLE_FRAMES: u32 = 30;

/// Points one wheel notch of [`Inject::ClickNamedScrolling`] turns a list (negative: down).
const SCROLL_NOTCH: f32 = -150.0;

/// Points one [`Inject::WheelToTop`] turns a screen up at once (positive: up), more than any
/// form here is tall.
const WHEEL_TO_TOP: f32 = 3000.0;

/// J presses a `Seek` may make before it gives up (more than any list of the sample company).
const SEEK_PRESSES_MAX: u32 = 200;

impl Shot {
    /// The `<theme>/<state-id>` label that `--only` matches against.
    fn label(&self) -> String {
        format!("{}/{}", self.theme.dir(), self.state)
    }

    /// The same shot in another theme. The top bar's theme button is named after the theme it
    /// shows ("Theme: Light"), so a click on it follows the theme.
    fn themed(mut self, theme: Theme) -> Self {
        self.theme = theme;
        for step in &mut self.after {
            if let Inject::ClickNamed(name) = step
                && name.starts_with("Theme: ")
            {
                *name = match theme {
                    Theme::Light | Theme::Audit => "Theme: Light",
                    Theme::Dark => "Theme: Dark",
                    Theme::Hc => "Theme: High contrast",
                };
            }
        }
        self
    }

    /// The same shot in another language, set before its keys (the shell's language, as the
    /// palette sets it).
    fn lang(mut self, code: &'static str) -> Self {
        self.lang = code;
        self
    }

    /// The same shot with a palette query typed after its keys.
    fn query(mut self, query: &'static str) -> Self {
        self.query = Some(query);
        self
    }

    /// The same shot with keys pressed after the query.
    fn then(mut self, keys: &[(Key, Modifiers)]) -> Self {
        self.after = keys.iter().map(|(k, m)| Inject::Key(*k, *m)).collect();
        self
    }

    /// The same shot with `text` typed after the keys of [`Shot::then`].
    fn type_text(mut self, text: &'static str) -> Self {
        self.after.push(Inject::Text(text));
        self
    }

    /// The same shot with nothing sent for `frames` frames after what came before it.
    fn wait(mut self, frames: u32) -> Self {
        self.after.push(Inject::Wait(frames));
        self
    }

    /// The same shot with the cursor moved to the row labelled `label` after what came before it.
    fn seek(mut self, label: &'static str) -> Self {
        self.after.push(Inject::Seek(label));
        self
    }

    /// As [`Shot::seek`], pressing `key` with `modifiers` until the cursor label is `label`.
    fn seek_by(mut self, key: Key, modifiers: Modifiers, label: &'static str) -> Self {
        self.after.push(Inject::SeekBy(key, modifiers, label));
        self
    }

    /// The same shot with a check, after what came before it, that the top screen is titled
    /// `title` and its cursor is on `cursor` (when given).
    fn expect(mut self, title: &'static str, cursor: Option<&'static str>) -> Self {
        self.after.push(Inject::Expect(Expect {
            title,
            key_bar: None,
            cursor,
        }));
        self
    }

    /// As [`Shot::expect`], also requiring the key bar name `key_bar`.
    fn expect_bar(mut self, title: &'static str, key_bar: &'static str) -> Self {
        self.after.push(Inject::Expect(Expect {
            title,
            key_bar: Some(key_bar),
            cursor: None,
        }));
        self
    }

    /// As [`Shot::expect_bar`], also requiring the cursor row.
    fn expect_in(
        mut self,
        title: &'static str,
        key_bar: &'static str,
        cursor: &'static str,
    ) -> Self {
        self.after.push(Inject::Expect(Expect {
            title,
            key_bar: Some(key_bar),
            cursor: Some(cursor),
        }));
        self
    }

    /// The same shot with `file` handed to the next open-file dialog, after what came before it.
    fn script_file(mut self, file: ScriptedFile) -> Self {
        self.after.push(Inject::ScriptFile(file));
        self
    }

    /// The same shot with the next save dialog answering `target`, after what came before it.
    fn script_save(mut self, target: SaveTarget) -> Self {
        self.after.push(Inject::ScriptSave(target));
        self
    }

    /// The same shot with `build`'s screen pushed after what came before it (see
    /// [`Inject::PushScreen`]).
    fn push_screen(mut self, build: fn(&Path) -> Box<dyn ledgerly_app::Screen>) -> Self {
        self.after.push(Inject::PushScreen(build));
        self
    }

    /// The same shot with the app's state changed after what came before it (see
    /// [`Inject::App`]).
    fn app(mut self, change: fn(&mut ledgerly_app::AppCtx)) -> Self {
        self.after.push(Inject::App(change));
        self
    }

    /// The same shot with the API worker held after what came before it (see
    /// [`Inject::HoldWorker`]).
    fn hold_worker(mut self) -> Self {
        self.after.push(Inject::HoldWorker);
        self
    }

    /// The same shot with the books taken from the shell after what came before it (see
    /// [`Inject::DropBooks`]).
    /// Holds file jobs from here on (see [`Inject::HoldFiles`]).
    fn hold_files(mut self) -> Self {
        self.after.push(Inject::HoldFiles);
        self
    }

    fn drop_books(mut self) -> Self {
        self.after.push(Inject::DropBooks);
        self
    }

    /// The same shot with the company left opening and no name known (see
    /// [`Inject::OpenUnnamed`]).
    fn open_unnamed(mut self) -> Self {
        self.after.push(Inject::OpenUnnamed);
        self
    }

    /// The same shot with a click on the widget named `name` after what came before it (see
    /// [`Inject::ClickNamed`]).
    fn click_named(mut self, name: &'static str) -> Self {
        self.after.push(Inject::ClickNamed(name));
        self
    }

    /// The same shot with a click near the left end of the widget named `name` (see
    /// [`Inject::ClickNamedStart`]).
    fn click_named_start(mut self, name: &'static str) -> Self {
        self.after.push(Inject::ClickNamedStart(name));
        self
    }

    /// The same shot with a click on the row `name` of a scrolling list, in which the row
    /// `visible` is on screen (see [`Inject::ClickNamedScrolling`]).
    fn click_named_scrolling(mut self, name: &'static str, visible: &'static str) -> Self {
        self.after.push(Inject::ClickNamedScrolling(name, visible));
        self
    }

    /// The same shot with a click on the option `option` of the list `list` on a scrolling
    /// form, in which the widget `visible` is on screen (see [`Inject::ClickNamedInScrolling`]).
    fn click_named_in_scrolling(
        mut self,
        list: &'static str,
        option: &'static str,
        visible: &'static str,
    ) -> Self {
        self.after
            .push(Inject::ClickNamedInScrolling(list, option, visible));
        self
    }

    /// The same shot scrolled until `count` widgets named `name` are on screen (see
    /// [`Inject::ScrollUntilShown`]).
    fn scroll_until_shown(
        mut self,
        name: &'static str,
        count: usize,
        visible: &'static str,
    ) -> Self {
        self.after
            .push(Inject::ScrollUntilShown(name, count, visible));
        self
    }

    /// The same shot with the screen scrolled back to its top by the wheel over the widget
    /// `over` (see [`Inject::WheelToTop`]).
    fn wheel_to_top(mut self, over: &'static str) -> Self {
        self.after.push(Inject::WheelToTop(over));
        self
    }

    /// The same shot with the assistant on (the later release), as the mock's `ai=on` pages.
    fn ai_on(mut self) -> Self {
        self.ai = true;
        self
    }

    /// The same shot taken on another company file.
    fn on(mut self, company: Fixture) -> Self {
        self.company = company;
        self
    }

    /// The same shot with `keys` pressed after what came before them.
    fn press(mut self, keys: &[(Key, Modifiers)]) -> Self {
        self.after
            .extend(keys.iter().map(|(k, m)| Inject::Key(*k, *m)));
        self
    }
}

/// The payroll sample's attendance tab with a new attendance voucher dated 31-12-2026 (key 3,
/// Alt+C, the date retyped): the start of the mock's `payroll.attendance-voucher` and
/// `payroll.attendance-autofill`.
fn attendance_voucher(state: &'static str) -> Shot {
    let palette = (Key::K, Modifiers::COMMAND);
    shot(state, &[palette])
        .on(Fixture::Payroll)
        .query("Payroll")
        .then(&[(Key::Enter, Modifiers::NONE)])
        .wait(30)
        .press(&[(Key::Num3, Modifiers::NONE)])
        .wait(30)
        .press(&[(Key::C, Modifiers::ALT)])
        .wait(10)
        .click_named("Date")
        .wait(2)
        .press(&[(Key::Backspace, Modifiers::NONE)])
        .wait(1)
        .press(&[(Key::Backspace, Modifiers::NONE)])
        .wait(1)
        .press(&[(Key::Backspace, Modifiers::NONE)])
        .wait(1)
        .press(&[(Key::Backspace, Modifiers::NONE)])
        .wait(1)
        .press(&[(Key::Backspace, Modifiers::NONE)])
        .wait(1)
        .press(&[(Key::Backspace, Modifiers::NONE)])
        .wait(1)
        .press(&[(Key::Backspace, Modifiers::NONE)])
        .wait(1)
        .press(&[(Key::Backspace, Modifiers::NONE)])
        .wait(1)
        .press(&[(Key::Backspace, Modifiers::NONE)])
        .wait(1)
        .press(&[(Key::Backspace, Modifiers::NONE)])
        .wait(1)
        .type_text("31-12-2026")
        .wait(5)
}

/// The payroll sample's Masters tab on the pay heads (key 7, then Alt+Right five times): the
/// start of the mock's `payroll.pay-head-*` states.
fn pay_heads(state: &'static str) -> Shot {
    let palette = (Key::K, Modifiers::COMMAND);
    let mut s = shot(state, &[palette])
        .on(Fixture::Payroll)
        .query("Payroll")
        .then(&[(Key::Enter, Modifiers::NONE)])
        .wait(30)
        .press(&[(Key::Num7, Modifiers::NONE)])
        .wait(30);
    for _ in 0..5 {
        s = s.press(&[(Key::ArrowRight, Modifiers::ALT)]).wait(10);
    }
    s
}

/// The payroll sample's Masters tab on the salary details (key 7, then Alt+Right six times): the
/// start of the mock's `payroll.salary-*` states.
fn salary_details(state: &'static str) -> Shot {
    let mut s = pay_heads(state);
    s = s.press(&[(Key::ArrowRight, Modifiers::ALT)]).wait(10);
    s
}

fn shot(state: &'static str, keys: &[(Key, Modifiers)]) -> Shot {
    Shot {
        state,
        theme: Theme::Light,
        lang: "en",
        keys: keys.to_vec(),
        query: None,
        after: Vec::new(),
        company: Fixture::Godavari,
        ai: false,
    }
}

const NONE: Modifiers = Modifiers::NONE;
const ESC: (Key, Modifiers) = (Key::Escape, Modifiers::NONE);
/// Shift+Enter: back to the previous field of an entry screen.
const SHIFT_ENTER: (Key, Modifiers) = (Key::Enter, Modifiers::SHIFT);

/// The title Home takes while its comparison dialog (`home.nudge-open`) is open.
const HOME_COMPARE_TITLE: &str = "Compare vouchers";
/// The title Home takes while rule D-02's settings (`home.adjust-rule`) are open.
const HOME_RULE_TITLE: &str = "Rule D-02";

/// Frames a fresh shell may take to show a clean Home before the run stops.
const HOME_FRAMES_MAX: u32 = 600;

/// The balance sheet's Sundry Debtors group (the mock's `balance-sheet.group`): B, the Current
/// Assets line, Enter, the Sundry Debtors line, Enter. Rows are picked by name, so a change to the
/// statement's row order cannot change the capture.
fn debtors_group(state: &'static str) -> Shot {
    shot(state, &[(Key::B, NONE)])
        .seek("Current Assets")
        .press(&[(Key::Enter, NONE)])
        .seek("Sundry Debtors")
        .press(&[(Key::Enter, NONE)])
        .expect("Sundry Debtors", Some("Shree Ganesh Traders"))
}

/// The ledger drill under [`debtors_group`] (the mock's `balance-sheet.ledger`): Shree Ganesh
/// Traders' vouchers.
fn debtors_ledger(state: &'static str) -> Shot {
    debtors_group(state)
        .seek("Shree Ganesh Traders")
        .press(&[(Key::Enter, NONE)])
        .expect("Shree Ganesh Traders", None)
}

/// The Ledger Monthly Summary of [`debtors_ledger`] (F6, round s44).
fn ledger_summary(state: &'static str) -> Shot {
    debtors_ledger(state)
        .press(&[(Key::F6, NONE)])
        .wait(30)
        .expect("Ledger Monthly Summary: Shree Ganesh Traders", None)
}

/// [`ledger_summary`] with Auto Column, Quarterly (round s57).
fn ledger_quarterly(state: &'static str) -> Shot {
    ledger_summary(state)
        .press(&[(Key::N, Modifiers::ALT)])
        .press(&[(Key::ArrowDown, NONE), (Key::Enter, NONE)])
        .wait(30)
        .expect(
            "Ledger Monthly Summary: Shree Ganesh Traders",
            Some("Closing Balance"),
        )
}

/// The Daily Breakup of November from [`ledger_summary`] (Ctrl+F6, round s56).
fn ledger_daily(state: &'static str) -> Shot {
    ledger_summary(state)
        .seek("Nov 2026")
        .press(&[(Key::F6, Modifiers::COMMAND)])
        .wait(30)
        .expect("Daily Breakup of Ledger: Shree Ganesh Traders", None)
}

/// The label of the voucher the mock's `balance-sheet.voucher` opens.
const DEBTORS_VOUCHER_ROW: &str = "SI/0412";

/// PB/0145 opened for display from the day book of 21 Nov 2026 (round s71), on `fixture`.
fn rcm_purchase_view(state: &'static str, fixture: Fixture) -> Shot {
    shot(state, &[(Key::D, NONE), (Key::F2, NONE)])
        .then(&[SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Enter, NONE)])
        .wait(20)
        .seek("Deccan Roadways")
        .press(&[(Key::Enter, Modifiers::COMMAND)])
        .wait(40)
        .on(fixture)
}

/// [`rcm_purchase_view`] with Alt+I's form open and filled as the mock's `rcmVoucher` types it:
/// `serial`, the date of issue 21-11-2026 and the day of receipt 18-11-2026.
fn rcm_issue_form(state: &'static str, serial: &'static str) -> Shot {
    rcm_purchase_view(state, Fixture::GodavariRcmDocuments)
        .press(&[(Key::I, Modifiers::ALT)])
        .wait(20)
        .then(&[SELECT_ALL])
        .type_text(serial)
        .press(&[(Key::Tab, NONE)])
        .type_text("21-11-2026")
        .press(&[(Key::Tab, NONE)])
        .type_text("18-11-2026")
}

/// The voucher drill under [`debtors_ledger`] (the mock's `balance-sheet.voucher`): SI/0412.
/// Ctrl+Enter opens the voucher for display (mock `balance-sheet.voucher`); Enter would open it for
/// alteration on the invoice screen (`sales-invoice.alter`, round s42).
fn debtors_voucher(state: &'static str) -> Shot {
    debtors_ledger(state)
        .seek(DEBTORS_VOUCHER_ROW)
        .press(&[(Key::Enter, Modifiers::COMMAND)])
        .expect("SI/0412", None)
}

/// The company name the setup captures type (the mock's sample company, index.html:489).
const SETUP_NAME: &str = "Godavari Drip & Pump Works";
/// The GSTIN the setup captures type; its first two digits fill the state (index.html:1868).
const SETUP_GSTIN: &str = "27ZZZZZ0000Z1ZQ";
/// The city the setup captures type (the mock's, index.html:1867).
const SETUP_CITY: &str = "Pune";
/// What is typed to find the company type: Partnership firm.
const SETUP_TYPE: &str = "Partnership";
/// The home folder the setup captures run with, relative to the repository root, so the default
/// company file (`~/Documents/Ledgerly/<name>.ledgerly`) is made here and never in the real
/// Documents folder. The capture shows the path as `~/Documents/...`, as a user sees it.
const SETUP_HOME: &str = "target/setup-capture/home";
/// The company file the setup captures create (the default under [`SETUP_HOME`]). The harness
/// removes it before a run, because the wizard does not overwrite a file.
const SETUP_FILE: &str =
    "target/setup-capture/home/Documents/Ledgerly/godavari-drip-pump-works.ledgerly";

/// A company setup capture, as a first-time user reaches it: the cold start (no company open) shows
/// the wizard, Enter goes from Start to Company (where the name field takes focus by itself), the
/// company form is filled by typing (Tab moves focus between its fields), then `after_company`
/// Enters move on from the company step.
fn setup_shot(state: &'static str, after_company: usize) -> Shot {
    let mut shot = shot(state, &[])
        .on(Fixture::Cold)
        .then(&[(Key::Enter, NONE)])
        .type_text(SETUP_NAME)
        // Type starts empty; Enter chooses it and moves to City.
        .press(&[(Key::Tab, NONE)])
        .type_text(SETUP_TYPE)
        .press(&[(Key::Enter, NONE)])
        .type_text(SETUP_CITY)
        .press(&[(Key::Tab, NONE)])
        .type_text(SETUP_GSTIN)
        // State, Registration type, GST filing, Books begin, then the Company file field, which
        // stays blank: the capture shows the default path under the user's Documents folder. The
        // file is the last field, so the first Enter after it continues (round s29).
        .press(&[
            (Key::Tab, NONE),
            (Key::Tab, NONE),
            (Key::Tab, NONE),
            (Key::Tab, NONE),
            (Key::Tab, NONE),
        ]);
    for _ in 0..after_company {
        shot = shot.press(&[(Key::Enter, NONE)]);
    }
    shot
}

/// The mock's invoice head on Godavari: F8 opens an item invoice, `party` and `place` typed, Sales
/// as the sales ledger and `order` as the buyer's order number, so the keyboard is on the first
/// item (design/mock-v2/index.html `INV_SEED`, lines 1261-1269).
fn godavari_invoice(
    state: &'static str,
    party: &'static str,
    place: &'static str,
    order: &'static str,
) -> Shot {
    let enter = (Key::Enter, NONE);
    let mut s = shot(state, &[(Key::F8, NONE)])
        .on(Fixture::Godavari)
        .type_text(party)
        .press(&[enter])
        .type_text(place)
        .press(&[enter])
        .type_text("Sales")
        .press(&[enter]);
    if !order.is_empty() {
        s = s.type_text(order);
    }
    s.press(&[enter])
}

/// The purchase form as a user reaches it from Home: F9.
/// The narration of the reverse-charge purchase (index.html, `rcmPurchase`).
const RCM_NARRATION: &str = "Freight on the Nilgiri consignment, Pune to Ahmednagar";

/// A purchase in accounting mode: Deccan Roadways' bill DR/0457 of 18-11-2026, place 27, GTA
/// freight for 10,000 and Enter on the blank second line, so the keyboard is on the supply date.
fn rcm_bill(start: Shot) -> Shot {
    rcm_bill_through(start, "GTA")
}

/// [`rcm_bill`] with the line through the ledger typed as `ledger`.
fn rcm_bill_through(start: Shot, ledger: &'static str) -> Shot {
    let enter = (Key::Enter, NONE);
    start
        .expect("Purchase", None)
        .press(&[
            (Key::H, Modifiers::COMMAND),
            (Key::ArrowDown, NONE),
            (Key::Enter, NONE),
        ])
        .type_text("DR/0457")
        .press(&[enter])
        .type_text("18-11-2026")
        .press(&[enter])
        .type_text("Deccan")
        .press(&[enter])
        .type_text("27")
        .press(&[enter])
        .type_text(ledger)
        .press(&[enter])
        .type_text("10000")
        .press(&[enter, enter])
}

fn purchase_start(state: &'static str) -> Shot {
    shot(state, &[(Key::F9, NONE)]).on(Fixture::Godavari)
}

/// An item invoice head on Godavari, opened by `start`, whose top screen is titled `title`:
/// `party` and `place` typed, `ledger` as the sales or purchase ledger and `reference` as the
/// supplier's or original invoice number dated `reference_date`, so the keyboard is on the first item.
fn godavari_bill(
    start: Shot,
    title: &'static str,
    party: &'static str,
    place: &'static str,
    ledger: &'static str,
    reference: &'static str,
    reference_date: &'static str,
) -> Shot {
    let enter = (Key::Enter, NONE);
    let start = start.expect(title, None);
    // The Enter order of the head follows the help pages (see `ItemInvoiceScreen::order`): a
    // purchase asks the supplier's invoice number and date, then the party, the purchase ledger
    // and the place; a note asks the party, the original invoice number and date, the ledger and
    // the place.
    if title == "Purchase" {
        start
            .type_text(reference)
            .press(&[enter])
            .type_text(reference_date)
            .press(&[enter])
            .type_text(party)
            .press(&[enter])
            .type_text(ledger)
            .press(&[enter])
            .type_text(place)
            .press(&[enter])
    } else {
        start
            .type_text(party)
            .press(&[enter])
            .type_text(reference)
            .press(&[enter])
            .type_text(reference_date)
            .press(&[enter])
            .type_text(ledger)
            .press(&[enter])
            .type_text(place)
            .press(&[enter])
    }
}

/// The two lines of the mock's `sales-invoice.price-level` (index.html `INV_SEED`), typed with no
/// rate: 12 of the hand sprayer and 20 of the nozzle set. After each quantity a wait lets the
/// engine's rate (and the sprayer's discount) land, then Enter goes through Rate and Disc % (the
/// discount brings that column out) to the next line.
fn price_level_invoice(shot: Shot) -> Shot {
    let enter = (Key::Enter, NONE);
    let mut shot = shot;
    for (item, qty) in [("Hand sprayer", "12"), ("Brass nozzle", "20")] {
        shot = shot
            .type_text(item)
            .press(&[enter])
            .type_text(qty)
            .press(&[enter])
            .wait(40)
            .press(&[enter, enter]);
    }
    shot.wait(20)
}

/// The Price List from the palette, with the stock group Pumps and sprayers picked, `level` typed
/// and Applicable From typed as 01-11-2026 over the day's date it opens with.
fn price_list(shot: Shot, level: &'static str) -> Shot {
    shot.query("Price list")
        .then(&[(Key::Enter, NONE)])
        .wait(20)
        .click_named("Stock group")
        .click_named("Pumps and sprayers")
        .click_named("Price Level")
        .type_text(level)
        .click_named("Applicable From")
        .press(&[(Key::End, NONE)])
        .press(&[(Key::Backspace, NONE); 10])
        .type_text("01-11-2026")
        .wait(20)
}

/// One line typed into the keyboard's current line: item, quantity, rate, and Enter on the rate
/// goes on to the next line (the discount column is hidden).
fn invoice_line(shot: Shot, item: &'static str, qty: &'static str, rate: &'static str) -> Shot {
    let enter = (Key::Enter, NONE);
    shot.type_text(item)
        .press(&[enter])
        .type_text(qty)
        .press(&[enter])
        .type_text(rate)
        .press(&[enter])
}

/// The create-ledger form filled as the mock draws it (index.html:1790-1810), by clicks on the
/// named widgets, since no key opens the Under list or ticks its boxes: Alt+C opens the form, the
/// name is typed, Under is Sundry Debtors (the list is scrolled until the row shows), Bill-wise and
/// Party details are on, the credit days are 30 and `gstin` is typed.
fn jadhav_form(state: &'static str, gstin: &'static str) -> Shot {
    shot(state, &[(Key::M, NONE), (Key::C, Modifiers::ALT)])
        .click_named("Name")
        .type_text("Jadhav Irrigation Services")
        .click_named("Under")
        .click_named_scrolling("Sundry Debtors", "Bank Accounts")
        .click_named("Bill-wise")
        .click_named("Party details")
        // The credit days come before the GSTIN: its check line moves the rows below it.
        .click_named("Credit days")
        .type_text("30")
        .click_named("GSTIN")
        .type_text(gstin)
        .expect("Masters", None)
}

/// A new ledger as the mock's UIN holder form (round s74): the name, Under = Sundry Debtors,
/// Party details on, Registration picked as UIN holder by clicks, then the UIN typed.
fn uin_form(state: &'static str, uin: &'static str) -> Shot {
    shot(state, &[(Key::M, NONE), (Key::C, Modifiers::ALT)])
        .click_named("Name")
        .type_text("Consulate of Fictia, Mumbai")
        .click_named("Under")
        .click_named_scrolling("Sundry Debtors", "Bank Accounts")
        .click_named("Party details")
        .click_named("Registration")
        .click_named("UIN holder")
        .click_named("UIN")
        .type_text(uin)
        .expect("Masters", None)
}

/// The mock's three lines of SI/0418: 25 rolls of lateral, 67 nozzle sets, 40 sprayers.
fn three_lines(shot: Shot) -> Shot {
    let shot = invoice_line(shot, "Drip lateral", "25", "3850");
    let shot = invoice_line(shot, "Brass nozzle", "67", "505");
    invoice_line(shot, "Hand sprayer", "40", "1450")
}

/// The mock's narration of SI/0418, typed once the keyboard is past the last line.
const SI_NARRATION: &str = "Against PO SGT/PO/1131";

/// The audit set: what a user reaches from the real cold start (no company open) by the sidebar's
/// entries, the keys and the palette, plus the first-run states with no mock state. Written to
/// `<out>/audit/<id>.ppm` with `--audit`; `design/REAL-PATH-AUDIT.md` judges each image.
fn audit_shots() -> Vec<Shot> {
    let palette = (Key::K, Modifiers::COMMAND);
    let enter = (Key::Enter, NONE);
    let cold = |id: &'static str, keys: &[(Key, Modifiers)]| {
        let mut s = shot(id, keys).on(Fixture::Cold);
        s.theme = Theme::Audit;
        s
    };
    let by_palette =
        |id: &'static str, query: &'static str| cold(id, &[palette]).query(query).then(&[enter]);
    vec![
        cold("cold.palette", &[palette]),
        cold("cold.start-open-selected", &[]).then(&[(Key::ArrowDown, NONE)]),
        cold("cold.rail", &[(Key::Backslash, Modifiers::COMMAND)]),
        cold("cold.new-tab", &[(Key::T, Modifiers::COMMAND)]),
        cold("cold.keys-help", &[(Key::Questionmark, NONE)]),
        cold("cold.sales-f8", &[(Key::F8, NONE)]),
        cold("cold.purchase-f9", &[(Key::F9, NONE)]),
        cold("cold.payment-f5", &[(Key::F5, NONE)]),
        cold("cold.receipt-f6", &[(Key::F6, NONE)]),
        cold("cold.masters-m", &[(Key::M, NONE)]),
        cold("cold.day-book-d", &[(Key::D, NONE)]),
        cold("cold.balance-sheet-b", &[(Key::B, NONE)]),
        cold("cold.gst-g", &[(Key::G, NONE)]),
        by_palette("cold.home", "Home"),
        by_palette("cold.review", "Review queue"),
        by_palette("cold.masters", "Masters"),
        by_palette("cold.quick-entry", "Plain-words entry"),
        by_palette("cold.ask", "Ask your books"),
        by_palette("cold.purchase-bill", "Purchase from bill photo"),
        by_palette("cold.import", "Import from another app"),
        by_palette("cold.bank", "Bank reconciliation"),
        by_palette("cold.ai-settings", "AI and privacy"),
        by_palette("cold.contra", "Contra"),
        by_palette("cold.journal", "Journal"),
    ]
}

/// The registry: every light shot of [`light_shots`], then a dark and a high-contrast copy of each
/// one the mock has a capture of in that theme (`design/mock-v2/captures/states/<theme>/`).
/// Prefixes of the entry states whose figures come from the engine one answer after another
/// (voucher number, tax, balance): the capture waits longer for them.
const ENGINE_SETTLED: [&str; 6] = [
    "payroll.",
    "purchase.",
    "journal.",
    "credit-note.",
    "debit-note.",
    "contra.",
];

/// The Hindi set: the same flows as the English shots they copy, with the shell's language set to
/// Hindi before the keys. Each is named for its mock state (`hi.<screen>.<state>`, all in
/// `design/mock-v2/states.json`). Flows that pick rows by their English name keep working because
/// the names they pick are data (party and ledger names), not translated words.
fn hindi_shots(english: &[Shot]) -> Vec<Shot> {
    const COPIES: [(&str, &str); 9] = [
        ("home.default", "hi.home.default"),
        ("payment.account-list", "hi.payment.account-list"),
        ("sales-invoice.default", "hi.sales-invoice.default"),
        (
            "sales-invoice.print-preview",
            "hi.sales-invoice.print-preview",
        ),
        ("masters.ledgers", "hi.masters.ledgers"),
        ("balance-sheet.default", "hi.balance-sheet.default"),
        ("gst.gstr1", "hi.gst.gstr1"),
        ("bank.default", "hi.bank.default"),
        ("setup.welcome", "hi.setup.welcome"),
    ];
    COPIES
        .iter()
        .filter_map(|(from, to)| {
            english.iter().find(|s| s.state == *from).map(|s| {
                let mut copy = s.clone().lang("hi");
                copy.state = to;
                copy
            })
        })
        .collect()
}

/// What a state photographed in the smallest window is named with (UX review F-18).
const SMALL: &str = "small.";

/// The smallest window the app allows (`shell::run`), in points.
const SMALL_SIZE: [f32; 2] = [800.0, 520.0];

/// The shots taken again in the smallest window, as the mock's `small.*` states are.
fn small_shots(english: &[Shot]) -> Vec<Shot> {
    const COPIES: [(&str, &str); 3] = [
        ("home.default", "small.home.default"),
        ("sales-invoice.default", "small.sales-invoice.default"),
        ("balance-sheet.default", "small.balance-sheet.default"),
    ];
    COPIES
        .iter()
        .filter_map(|(from, to)| {
            english.iter().find(|s| s.state == *from).map(|s| {
                let mut copy = s.clone();
                copy.state = to;
                copy
            })
        })
        .collect()
}

/// What a state photographed in a wide window is named with (UX review F-19, round s31). The mock
/// has no such states: the shots check that content stops at 1200 points and is centred.
const WIDE: &str = "wide.";

/// A wide window, in points: a full HD screen.
const WIDE_SIZE: [f32; 2] = [1920.0, 1080.0];

/// The shots taken again in a wide window (light theme only, as no mock state pairs with them).
fn wide_shots(english: &[Shot]) -> Vec<Shot> {
    const COPIES: [(&str, &str); 3] = [
        ("home.default", "wide.home.default"),
        ("sales-invoice.default", "wide.sales-invoice.default"),
        ("balance-sheet.default", "wide.balance-sheet.default"),
    ];
    COPIES
        .iter()
        .filter_map(|(from, to)| {
            english.iter().find(|s| s.state == *from).map(|s| {
                let mut copy = s.clone();
                copy.state = to;
                copy
            })
        })
        .collect()
}

/// The window a shot is taken in. `CAPTURE_SIZE=<width>x<height>` (points) takes every shot at
/// another size, to check that nothing is cut off on wide or small windows.
fn window_size(state: &str) -> [f32; 2] {
    let asked = std::env::var("CAPTURE_SIZE").ok().and_then(|v| {
        let (w, h) = v.split_once('x')?;
        Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?])
    });
    let own = if state.starts_with(SMALL) {
        SMALL_SIZE
    } else if state.starts_with(WIDE) {
        WIDE_SIZE
    } else {
        [1280.0, 800.0]
    };
    asked.unwrap_or(own)
}

/// `CAPTURE_LANG=<code>` and `CAPTURE_THEME=<light|dark|hc>` take every shot in another language or
/// theme, as `CAPTURE_SIZE` does at another size: to check a screen that has no mock state in
/// them. The widgets a flow clicks and the rows it seeks by their English words are looked for by
/// that language's words.
fn as_asked(mut shot: Shot) -> Shot {
    if let Ok(n) = std::env::var("DEBUG_STEPS") {
        shot.after.truncate(n.parse().unwrap());
    }
    if let Ok(theme) = std::env::var("CAPTURE_THEME") {
        shot = shot.themed(match theme.as_str() {
            "light" => Theme::Light,
            "dark" => Theme::Dark,
            "hc" => Theme::Hc,
            other => panic!("no theme {other:?}"),
        });
    }
    let Ok(code) = std::env::var("CAPTURE_LANG") else {
        return shot;
    };
    let tr = ledgerly_app::i18n::Catalog::builtin().unwrap().tr(&code);
    shot.lang = Box::leak(code.into_boxed_str());
    let said = |name: &mut &'static str| {
        // "2. Tax deducted" is a row's number and the field's words.
        let (row, words) = match name.split_once(". ") {
            Some((n, words)) if n.parse::<u8>().is_ok() => (format!("{n}. "), words),
            _ => (String::new(), *name),
        };
        *name = Box::leak(format!("{row}{}", tr.lit(words)).into_boxed_str());
    };
    for step in &mut shot.after {
        match step {
            Inject::ClickNamed(a)
            | Inject::ClickNamedStart(a)
            | Inject::WheelToTop(a)
            | Inject::Seek(a)
            | Inject::SeekBy(_, _, a) => said(a),
            Inject::ClickNamedScrolling(a, b) | Inject::ScrollUntilShown(a, _, b) => {
                said(a);
                said(b);
            }
            Inject::ClickNamedInScrolling(a, b, c) => {
                said(a);
                said(b);
                said(c);
            }
            Inject::Expect(expect) => {
                if let Some(cursor) = &mut expect.cursor {
                    said(cursor);
                }
            }
            Inject::Key(..)
            | Inject::Text(_)
            | Inject::Wait(_)
            | Inject::ScriptFile(_)
            | Inject::ScriptSave(_)
            | Inject::HoldWorker
            | Inject::HoldFiles
            | Inject::DropBooks
            | Inject::OpenUnnamed
            | Inject::App(_)
            | Inject::PushScreen(_) => {}
        }
    }
    shot
}

/// The words a file-import flow clicks and checks, in one language (the app's `import.file.*`
/// strings of `en.toml` or `hi.toml`), so the English and Hindi shots run the same flow.
struct FileImportWords {
    /// The state id prefix: `""` or `"hi."`.
    prefix: &'static str,
    /// The shell's language code.
    lang: &'static str,
    /// The import screen's key bar name (`import.title` in this language; the harness reads
    /// the screen's title in English).
    key_bar: &'static str,
    masters: &'static str,
    transactions: &'static str,
    ignore: &'static str,
    guid_yes: &'static str,
    backup_yes: &'static str,
    backup_no: &'static str,
    run: &'static str,
    missing_choice: &'static str,
    imported: &'static str,
    overwritten: &'static str,
}

const FILE_IMPORT_EN: FileImportWords = FileImportWords {
    prefix: "",
    lang: "en",
    key_bar: "Import from another app",
    masters: "Masters (groups and ledgers)",
    transactions: "Transactions (vouchers)",
    ignore: "Ignore duplicates: keep the existing master as it is",
    guid_yes: "Overwrite the voucher in the company with the file's",
    backup_yes: "Yes: back up the company first, into the Backups folder beside the company file",
    backup_no: "No: import without a backup",
    run: "Import the file",
    missing_choice: "Error: choose what to do with a master that is already in the company",
    imported: "Masters: 2 created, 0 altered, 0 combined, 0 ignored, 1 not imported.",
    overwritten: "Transactions: 0 created, 1 altered, 0 combined, 0 ignored, 0 not imported.",
};

const FILE_IMPORT_HI: FileImportWords = FileImportWords {
    prefix: "hi.",
    lang: "hi",
    key_bar: "दूसरे ऐप से आयात",
    masters: "मास्टर (समूह और लेजर)",
    transactions: "लेन-देन (वाउचर)",
    ignore: "दोहराव छोड़ें: मौजूदा मास्टर जैसा है वैसा रखें",
    guid_yes: "कंपनी के वाउचर को फ़ाइल के वाउचर से बदलें",
    backup_yes: "हाँ: पहले कंपनी का बैकअप लें, कंपनी फ़ाइल के पास के Backups फ़ोल्डर में",
    backup_no: "नहीं: बिना बैकअप के आयात करें",
    run: "फ़ाइल आयात करें",
    missing_choice: "त्रुटि: चुनें कि कंपनी में पहले से मौजूद मास्टर का क्या करें",
    imported: "मास्टर: 2 बने, 0 बदले, 0 जोड़े, 0 छोड़े, 1 आयात नहीं हुए।",
    overwritten: "लेन-देन: 0 बने, 1 बदले, 0 जोड़े, 0 छोड़े, 0 आयात नहीं हुए।",
};

/// S22: Alt+O on the sample company opens the import screen at the import from a file; the
/// mock's `import.file-*` states and their Hindi copies.
fn file_import_shots(w: &FileImportWords) -> Vec<Shot> {
    let id = |state: &str| -> &'static str {
        Box::leak(format!("{}import.file-{state}", w.prefix).into_boxed_str())
    };
    let check =
        |s: Shot, text: &'static str| s.expect_in("Import from another app", w.key_bar, text);
    let alt_o = [(Key::O, Modifiers::ALT)];
    vec![
        shot(id("masters"), &alt_o)
            .lang(w.lang)
            .click_named(w.masters)
            .click_named(w.ignore)
            .click_named(w.backup_no)
            .script_file(ScriptedFile::LedgersFromOldApp)
            .press(&[(Key::O, Modifiers::COMMAND)]),
        check(
            shot(id("missing-choice"), &alt_o)
                .lang(w.lang)
                .click_named(w.masters)
                .script_file(ScriptedFile::LedgersFromOldApp)
                .press(&[(Key::O, Modifiers::COMMAND)])
                .click_named(w.run)
                .wait(20),
            w.missing_choice,
        ),
        check(
            shot(id("imported"), &alt_o)
                .lang(w.lang)
                .click_named(w.masters)
                .click_named(w.ignore)
                .click_named(w.backup_no)
                .script_file(ScriptedFile::LedgersFromOldApp)
                .press(&[(Key::O, Modifiers::COMMAND)])
                .click_named(w.run)
                .wait(60),
            w.imported,
        ),
        shot(id("error"), &alt_o)
            .lang(w.lang)
            .click_named(w.masters)
            .click_named(w.ignore)
            .click_named(w.backup_no)
            .script_file(ScriptedFile::NotXml)
            .press(&[(Key::O, Modifiers::COMMAND)])
            .click_named(w.run)
            .wait(60),
        // Transactions chosen; the GUID choice stays on its default, Do not overwrite.
        shot(id("transactions"), &alt_o)
            .lang(w.lang)
            .click_named(w.transactions)
            .click_named(w.backup_no)
            .script_file(ScriptedFile::VouchersFromOldApp)
            .press(&[(Key::O, Modifiers::COMMAND)]),
        // The masters first (Hamali Charges is not in the sample), then the payment twice with
        // overwrite on: the second import alters the voucher the first one posted.
        check(
            shot(id("overwritten"), &alt_o)
                .lang(w.lang)
                .click_named(w.masters)
                .click_named(w.ignore)
                .click_named(w.backup_no)
                .script_file(ScriptedFile::LedgersFromOldApp)
                .press(&[(Key::O, Modifiers::COMMAND)])
                .click_named(w.run)
                .wait(60)
                // Alt+O on the import screen goes back to the top of the file form.
                .press(&alt_o)
                .wait(5)
                .click_named(w.transactions)
                .click_named(w.guid_yes)
                .script_file(ScriptedFile::VouchersFromOldApp)
                .press(&[(Key::O, Modifiers::COMMAND)])
                .click_named(w.run)
                .wait(60)
                .click_named(w.run)
                .wait(60),
            w.overwritten,
        ),
        // Yes to the backup: the company is copied into Backups beside it before the import.
        check(
            shot(id("backed-up"), &alt_o)
                .lang(w.lang)
                .click_named(w.masters)
                .click_named(w.ignore)
                .click_named(w.backup_yes)
                .script_file(ScriptedFile::LedgersFromOldApp)
                .press(&[(Key::O, Modifiers::COMMAND)])
                .click_named(w.run)
                .wait(60),
            w.imported,
        ),
    ]
}

fn shots() -> Vec<Shot> {
    let mut light = light_shots();
    light.extend(s13_shots());
    light.extend(s30::shots());
    light.extend(s111::shots());
    light.extend(s112::shots());
    light.extend(s111_tds::shots());
    light.extend(hindi_shots(&light));
    light.extend(small_shots(&light));
    light.extend(wide_shots(&light));
    light.extend(file_import_shots(&FILE_IMPORT_EN));
    light.extend(file_import_shots(&FILE_IMPORT_HI));
    let mock = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../design/mock-v2/captures/states");
    let mut all = light.clone();
    for theme in [Theme::Dark, Theme::Hc] {
        all.extend(
            light
                .iter()
                .filter(|s| {
                    mock.join(theme.dir())
                        .join(format!("{}.webp", s.state))
                        .is_file()
                })
                .map(|s| s.clone().themed(theme)),
        );
    }
    all
}

/// The light registry: one entry per image, named by the mock state id it should match.
fn light_shots() -> Vec<Shot> {
    let palette = (Key::K, Modifiers::COMMAND);
    vec![
        shot("home.default", &[]).wait(60).expect("Home", None),
        // The possible-double-payment nudge's Compare button (rule D-02) opens the comparison.
        shot("home.nudge-open", &[])
            .click_named("Compare")
            .expect_bar("Home", "Compare vouchers"),
        // Enter on the comparison opens rule D-02's settings (round s32).
        shot("home.adjust-rule", &[])
            .click_named("Compare")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Home", "Rule D-02"),
        // Recent needs a choice first: open the balance sheet from the palette, go back, and
        // reopen the palette on the empty query (index.html:1115 lists recents there).
        shot("palette.default", &[palette])
            .query("Balance sheet")
            .then(&[(Key::Enter, NONE), ESC, palette]),
        shot("palette.search", &[palette]).query("bal"),
        shot("palette.voucher", &[palette]).query("#0412"),
        shot("palette.commands", &[palette]).query(">"),
        // The Review queue opens from the palette ("Review queue" is a screen row there).
        shot("review.empty", &[palette])
            .query("Review queue")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Main),
        shot("palette.no-results", &[palette]).query("zzqx"),
        shot("balance-sheet.default", &[(Key::B, NONE)]),
        // The mock's `balance-sheet.auto-column` and `.monthly` (round s41).
        shot("balance-sheet.auto-column", &[(Key::B, NONE)]).press(&[(Key::N, Modifiers::ALT)]),
        shot("balance-sheet.monthly", &[(Key::B, NONE)])
            .press(&[(Key::N, Modifiers::ALT)])
            .press(&[
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::Enter, NONE),
            ]),
        shot(
            "balance-sheet.detailed",
            &[(Key::B, NONE), (Key::F1, Modifiers::ALT)],
        ),
        // The mock drills from the balance sheet into Sundry debtors (index.html:1594), then into
        // its first ledger (index.html:1600). Current Assets is the fourth line of the capture
        // company's condensed statement and Sundry Debtors the third line of its summary.
        debtors_group("balance-sheet.group"),
        // The mock's `balance-sheet.group-auto-column` and `.group-monthly` (round s42): Alt+N on
        // the drill; Monthly shows the group summary's Debit and Credit pair under each month.
        debtors_group("balance-sheet.group-auto-column").press(&[(Key::N, Modifiers::ALT)]),
        debtors_group("balance-sheet.group-monthly")
            .press(&[(Key::N, Modifiers::ALT)])
            .press(&[
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::Enter, NONE),
            ])
            .wait(30),
        debtors_ledger("balance-sheet.ledger"),
        // Round s44: F6 on the ledger's vouchers opens its Ledger Monthly Summary.
        debtors_ledger("balance-sheet.ledger-monthly")
            .press(&[(Key::F6, NONE)])
            .wait(30)
            .expect("Ledger Monthly Summary: Shree Ganesh Traders", None),
        // Round s56: Ctrl+F6 on November of the summary opens its Daily Breakup of Ledger.
        debtors_ledger("balance-sheet.ledger-daily")
            .press(&[(Key::F6, NONE)])
            .wait(30)
            .expect("Ledger Monthly Summary: Shree Ganesh Traders", None)
            .seek("Nov 2026")
            .press(&[(Key::F6, Modifiers::COMMAND)])
            .wait(30)
            .expect("Daily Breakup of Ledger: Shree Ganesh Traders", None),
        // Round s57: Alt+N on the summary (None or Quarterly), the quarters, F12 Show Total Column.
        ledger_summary("balance-sheet.ledger-monthly-auto-column")
            .press(&[(Key::N, Modifiers::ALT)]),
        ledger_quarterly("balance-sheet.ledger-quarterly"),
        ledger_quarterly("balance-sheet.ledger-quarterly-configure").press(&[(Key::F12, NONE)]),
        ledger_quarterly("balance-sheet.ledger-quarterly-total")
            .press(&[(Key::F12, NONE)])
            .press(&[(Key::ArrowDown, NONE), (Key::Enter, NONE)])
            .wait(30),
        // Round s57: F12 on the daily breakup, Show Highest Balance & Lowest Balance.
        ledger_daily("balance-sheet.ledger-daily-configure").press(&[(Key::F12, NONE)]),
        ledger_daily("balance-sheet.ledger-daily-highlow")
            .press(&[(Key::F12, NONE)])
            .press(&[(Key::ArrowDown, NONE), (Key::Enter, NONE)])
            .wait(30),
        shot("day-book.default", &[(Key::D, NONE)]),
        // Round s32: Enter on the day book's last voucher, JV/0032, opens it in alteration mode.
        shot(
            "journal.alter",
            &[(Key::D, NONE), (Key::End, NONE), (Key::Enter, NONE)],
        ),
        // Round s34: the mock's `sales-invoice.alter`. SI/0412, the day book's one voucher of
        // 14-11-2026 (Shree Ganesh Traders), opened with Enter on the invoice screen.
        shot(
            "sales-invoice.alter",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .then(&[SELECT_ALL])
        .type_text("14-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("14-11-2026")
        .press(&[(Key::Enter, NONE)])
        .seek("Shree Ganesh Traders")
        .press(&[(Key::Enter, NONE)])
        .wait(10),
        // Round s52: the mock's `day-book.altered-invoice`. SI/0412 opened as in
        // `sales-invoice.alter`, its second line (the nozzles) typed from 67 to 60 and saved with
        // Ctrl+A: back on the day book of 14 Nov with the notice. The keyboard starts on the
        // party; Place, Account, Reference, line 1's Item, Qty and Rate and line 2's Item come
        // before the nozzles' Qty (eight Enters). The quantity
        // is cleared with Backspace: Ctrl+A is Save on this screen.
        shot(
            "day-book.altered-invoice",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .then(&[SELECT_ALL])
        .type_text("14-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("14-11-2026")
        .press(&[(Key::Enter, NONE)])
        .seek("Shree Ganesh Traders")
        .press(&[(Key::Enter, NONE)])
        .wait(10)
        .expect("Sales alteration SI/0412", None)
        .press(&[(Key::Enter, NONE); 8])
        .press(&[(Key::Backspace, NONE); 4])
        .type_text("60")
        .press(&[(Key::Enter, NONE)])
        .wait(20)
        .press(&[(Key::A, Modifiers::COMMAND)])
        .wait(40)
        .expect("Day book", None),
        // Round s52: the mock's `sales-invoice.alter-cash`. SI/0415, the counter sale of 18 Nov
        // received in Cash, opened from the day book.
        shot(
            "sales-invoice.alter-cash",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .then(&[SELECT_ALL])
        .type_text("18-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("18-11-2026")
        .press(&[(Key::Enter, NONE)])
        .seek("Cash sale (unregistered)")
        .press(&[(Key::Enter, NONE)])
        .wait(10)
        .expect("Sales alteration SI/0415", None),
        // Round s52: the mock's `payroll.voucher-alter`. Journal 7, the Office salary for
        // October 2026 (31 Oct), opened from the day book: it is the date's first row, before
        // journal 8, the Factory's October salary.
        shot(
            "payroll.voucher-alter",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .on(Fixture::Payroll)
        .then(&[SELECT_ALL])
        .type_text("31-10-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("31-10-2026")
        .press(&[(Key::Enter, NONE)])
        .wait(10)
        .press(&[(Key::Enter, NONE)])
        .wait(20)
        .expect("Payroll voucher alteration 7", None),
        // s32: the mock's `receipt.alter-reconciled`. RC/0208 (reconciled with the bank on
        // 2 May 2026) opened from the day book, its sales amount changed from 10,20,000 to
        // 10,02,000 on the third Enter, and saved: the save asks to remove or retain the bank date.
        // The company's lock is moved back to 1 Apr so the voucher can be saved.
        shot(
            "receipt.alter-reconciled",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .on(Fixture::GodavariEarlyLock)
        .then(&[SELECT_ALL])
        .type_text("30-04-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("30-04-2026")
        .press(&[(Key::Enter, NONE)])
        // RC/0208 is the day's only voucher; its row is named by the other ledger.
        .seek("Saptagiri Commercial Bank A/c")
        .press(&[(Key::Enter, NONE)])
        .wait(10)
        .press(&[(Key::Enter, NONE), (Key::Enter, NONE), (Key::Enter, NONE)])
        .press(&[(Key::Backspace, NONE); 16])
        .type_text("1002000")
        .wait(10)
        .press(&[SELECT_ALL])
        .wait(10),
        // Round s51: the mock's `payment.alter-double-entry`. PY/0305 (31 Oct 2026, two credit
        // lines) opened from the day book in double entry mode; Rent typed 1,70,000 and Discount
        // received 13,400. The lock is moved back to 1 Apr so 31 Oct is open.
        shot(
            "payment.alter-double-entry",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .on(Fixture::GodavariEarlyLock)
        .then(&[SELECT_ALL])
        .type_text("31-10-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("31-10-2026")
        .press(&[(Key::Enter, NONE)])
        // The day's rows are named by their first ledger: JV/0029 and then PY/0305 both start
        // with Purchases (the seed's order), so the row after the first Purchases is PY/0305.
        .seek("Purchases")
        .press(&[(Key::J, NONE), (Key::Enter, NONE)])
        .wait(10)
        .expect("Payment alteration PY/0305", None)
        // The keyboard starts on line 1's ledger: seven Enters reach Rent's amount (line 4).
        // Eleven more pass the bank line's amount and open its bank details (Transaction type),
        // three pass Inst No. and Inst date and close it, the last reaches Discount received's
        // amount (line 10).
        .press(&[(Key::Enter, NONE); 7])
        .press(&[(Key::Backspace, NONE); 16])
        .type_text("170000")
        .press(&[(Key::Enter, NONE); 15])
        .press(&[(Key::Backspace, NONE); 16])
        .type_text("13400")
        .wait(10),
        // Round s51: the mock's `order.alter`. SO/0001 (18 Nov) opened from the day book.
        shot("order.alter", &[(Key::D, NONE), (Key::F2, Modifiers::ALT)])
            .on(Fixture::GodavariOrders)
            .then(&[SELECT_ALL])
            .type_text("18-11-2026")
            .press(&[(Key::Tab, NONE), SELECT_ALL])
            .type_text("18-11-2026")
            .press(&[(Key::Enter, NONE)])
            // The day book names a row by its party.
            .seek("Kisan Seva Kendra")
            .press(&[(Key::Enter, NONE)])
            .wait(10),
        // Round s51: the mock's `stock-note.alter`. DlvN/0001 (21 Nov, its own tracking number)
        // opened from the day book. Round s52: on the notes fixture, the bills pending sample the
        // mock's state names (STOCK_NOTE.alter), not the orders fixture's note against SO/0001.
        shot(
            "stock-note.alter",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .on(Fixture::GodavariNotes)
        .then(&[SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Enter, NONE)])
        // 21 Nov holds DlvN/0001 (Kisan Seva Kendra) and RN/0001 (Rupa Polymers).
        .seek("Kisan Seva Kendra")
        .press(&[(Key::Enter, NONE)])
        .wait(10)
        .expect("Delivery Note alteration DlvN/0001", None),
        // Round s51: the mock's `stock-journal.alter`. The transfer of `stock-journal.transfer`
        // (4 drip kits, Store Room to Main Location, 21 Nov) saved as SJ/0001, then opened from
        // the day book.
        journal_line(
            journal_line(
                shot("stock-journal.alter", &[(Key::F7, Modifiers::ALT)]),
                "Drip kit",
                "Store",
                "4",
                "5400",
            )
            .press(&[(Key::Enter, NONE)]),
            "Drip kit",
            "Main",
            "4",
            "5400",
        )
        .press(&[(Key::Enter, NONE)])
        .type_text("Kits moved to the shop floor")
        .press(&[(Key::A, Modifiers::COMMAND)])
        // The save notice stays 6 s (TOAST_SECONDS); the alteration is shown after it.
        .wait(420)
        .press(&[(Key::Escape, NONE)])
        .wait(10)
        .press(&[(Key::D, NONE), (Key::F2, Modifiers::ALT)])
        .press(&[SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Enter, NONE)])
        // A stock journal has no party and no ledger line, so its day book row has no name.
        .seek("")
        .press(&[(Key::Enter, NONE)])
        .wait(10)
        .on(Fixture::GodavariGodowns),
        // Round s51: the mock's `physical-stock.alter`. The count of `physical-stock.counted`
        // (11 drip kits in the Store Room, 21 Nov) saved as PhyStk/0001, then opened from the day
        // book.
        shot("physical-stock.alter", &[(Key::F7, Modifiers::COMMAND)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .type_text("Store")
            .press(&[(Key::Enter, NONE)])
            .type_text("11")
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(420)
            .press(&[(Key::Escape, NONE)])
            .wait(10)
            .press(&[(Key::D, NONE), (Key::F2, Modifiers::ALT)])
            .press(&[SELECT_ALL])
            .type_text("21-11-2026")
            .press(&[(Key::Tab, NONE), SELECT_ALL])
            .type_text("21-11-2026")
            .press(&[(Key::Enter, NONE)])
            // A physical stock voucher has no party and no ledger line: its row has no name.
            .seek("")
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .on(Fixture::GodavariGodowns),
        shot("gst.gstr1", &[(Key::G, NONE), (Key::Num1, NONE)]),
        // The mock's `gst.gstr1-quarterly` (round s40): a quarterly filer's GSTR-1 is the quarter.
        shot("gst.gstr1-quarterly", &[(Key::G, NONE), (Key::Num1, NONE)])
            .wait(20)
            .on(Fixture::GodavariQuarterly),
        // AI and privacy is reached from the palette. Release 1.0.0 has no AI (owner decision of
        // 2026-11-26): Off is selected, Local and Cloud are disabled, and key 1 is the only tier
        // key. The mock's ai-settings.local and .cloud states, and the assistant screens' AI-off
        // states (ask, bill photo, plain-words entry), are not reachable and are not captured.
        shot("ai-settings.off", &[palette])
            .query("AI and privacy")
            .then(&[(Key::Enter, NONE), (Key::Num1, NONE)]),
        // Backups and updates (round s23), reached from the palette. Alt+B backs up into
        // Backups beside the capture file; Enter opens the restore pane for the newest backup;
        // 2 is the Updates tab, off as it is by default.
        // Round s49: on the mock's backups (a full one, two of changes only, a manual one).
        shot("backup.default", &[palette])
            .on(Fixture::GodavariScheduledBackups)
            .query("Backups and updates")
            .then(&[(Key::Enter, NONE)])
            .wait(60)
            .expect("Backups and updates", None),
        // s32: the mock's `backup.weekly-days` (Weekly, Monday and Thursday chosen) and
        // `backup.monthly-dates` (Monthly on the 1st and the 15th), as clicked and typed.
        shot("backup.weekly-days", &[palette])
            .query("Backups and updates")
            .then(&[(Key::Enter, NONE)])
            .wait(60)
            .click_named("Weekly")
            .click_named("Mon")
            .click_named("Thu")
            .expect("Backups and updates", None),
        shot("backup.monthly-dates", &[palette])
            .query("Backups and updates")
            .then(&[(Key::Enter, NONE)])
            .wait(60)
            .click_named("Monthly")
            .click_named("On these dates")
            .type_text("1, 15")
            .expect("Backups and updates", None),
        shot("backup.backed-up", &[palette])
            .query("Backups and updates")
            .then(&[(Key::Enter, NONE)])
            .wait(60)
            .press(&[(Key::B, Modifiers::ALT)])
            .wait(120)
            .expect("Backups and updates", None),
        // Round s49: the mock restores its second row, the newest backup of changes only, and
        // names the full backup it reads.
        shot("backup.restore", &[palette])
            .on(Fixture::GodavariScheduledBackups)
            .query("Backups and updates")
            .then(&[(Key::Enter, NONE)])
            .wait(60)
            .press(&[(Key::ArrowDown, NONE)])
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .expect("Backups and updates", None),
        // A backup of an encrypted company asks for its vault password or recovery key.
        shot("backup.restore-encrypted", &[palette])
            .on(Fixture::GodavariEncryptedBackup)
            .query("Backups and updates")
            .then(&[(Key::Enter, NONE)])
            .wait(60)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .expect("Backups and updates", None),
        shot("backup.updates-off", &[palette])
            .query("Backups and updates")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num2, NONE)])
            .wait(10)
            .expect("Backups and updates", None),
        // The tabs are 1 GSTR-1, 2 GSTR-3B, 3 reconciliation (`screens/gst.rs`). The capture
        // company has no 2B data, so the reconciliation tab is the mock's empty state.
        // A composition company's GST returns open on CMP-08 for the last quarter ended before
        // the capture's 21 Nov 2026: July to September (index.html gst.cmp08).
        shot("gst.cmp08", &[(Key::G, NONE)])
            .on(Fixture::Composition)
            .wait(60)
            .expect_bar("GST returns", "CMP-08"),
        shot("gst.cmp08-no-category", &[(Key::G, NONE)])
            .on(Fixture::CompositionNoCategory)
            .wait(60)
            .expect_bar("GST returns", "CMP-08"),
        // The TDS and TCS screen from the palette (S25), on the TDS sample: the tabs are keys 1
        // to 4. The payment tab opens on the month of the oldest pending deduction, September.
        shot("tds.outstandings", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("TDS and TCS", None),
        // As the stat payment opens: no transaction type, so nothing is drafted (round s32).
        shot("tds.payment-no-mode", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num2, NONE)])
            .wait(30)
            .expect("TDS and TCS", None),
        shot("tds.payment", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num2, NONE)])
            .wait(30)
            .click_named("Transaction type")
            .type_text("NEFT")
            .wait(60)
            .expect("TDS and TCS", None),
        shot("tds.return", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num3, NONE)])
            .wait(10)
            .expect("TDS and TCS", None),
        // S27: Ctrl+E on the return asks the statement file's questions, none chosen; up answers
        // No, and Ctrl+A is refused while September's deduction is unpaid.
        shot("tds.statement", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num3, NONE)])
            .wait(10)
            .press(&[(Key::E, Modifiers::COMMAND)])
            .wait(10)
            .expect("TDS and TCS", None),
        shot("tds.statement-refused", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num3, NONE)])
            .wait(10)
            .press(&[(Key::E, Modifiers::COMMAND)])
            .wait(10)
            .press(&[(Key::ArrowUp, NONE)])
            .wait(10)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .expect("TDS and TCS", None),
        // S27: N on the return shows the Form 144 rows (sums to a party outside India), and
        // Ctrl+E there asks the opting-out confirmation and a per-deductee answer.
        shot("tds.return-abroad", &[palette])
            .on(Fixture::TdsAbroadReturn)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num3, NONE)])
            .wait(10)
            .press(&[(Key::N, NONE)])
            .wait(10)
            .expect("TDS and TCS", None),
        shot("tds.statement-abroad", &[palette])
            .on(Fixture::TdsAbroadReturn)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num3, NONE)])
            .wait(10)
            .press(&[(Key::N, NONE)])
            .wait(10)
            .press(&[(Key::E, Modifiers::COMMAND)])
            .wait(10)
            .expect("TDS and TCS", None),
        // September's deduction paid, its challan reconciled, then the file written.
        // Round s31: the TDS screen as on 15 Apr 2026, so the last quarter is January to March
        // 2026, a 1961 Act quarter: N shows its Form 27Q rows and Ctrl+E asks the questions with
        // each challan's split (the capture's own date is 21 Nov 2026, a 2025 Act quarter).
        shot("tds.statement-27q", &[])
            .on(Fixture::TdsAbroad27q)
            .push_screen(tds_on_15_april_2026)
            .wait(30)
            .press(&[(Key::Num3, NONE)])
            .wait(10)
            .press(&[(Key::N, NONE)])
            .wait(10)
            .press(&[(Key::E, Modifiers::COMMAND)])
            .wait(10)
            .expect("TDS and TCS", None),
        shot("tds.statement-written", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num2, NONE)])
            .wait(30)
            // The payment from the bank needs its transaction type before it posts (round s32).
            .click_named("Transaction type")
            .type_text("NEFT")
            .wait(60)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            // The transaction type keeps the keyboard, so the tab is clicked, not keyed.
            .click_named("Challans")
            .wait(30)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .type_text("0510308")
            .press(&[(Key::Tab, NONE)])
            .type_text("00061")
            .press(&[(Key::Tab, NONE)])
            .type_text("21-11-2026")
            .wait(10)
            .press(&[(Key::R, Modifiers::ALT)])
            .wait(60)
            .press(&[(Key::Num3, NONE)])
            .wait(30)
            .press(&[(Key::E, Modifiers::COMMAND)])
            .wait(10)
            .press(&[(Key::ArrowUp, NONE)])
            .wait(10)
            .script_save(SaveTarget::TdsStatement)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .expect("TDS and TCS", None),
        shot("tds.details", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num4, NONE)])
            .wait(10)
            .expect("TDS and TCS", None),
        // Round s61: the office set to Government asks how it deposits the tax.
        shot("tds.details-government", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num4, NONE)])
            .wait(10)
            .click_named("Government")
            .wait(10)
            .expect("TDS and TCS", None),
        // S27: Enter on the fourth ledger by name (Deccan Civil Contractors) opens its role form.
        shot("tds.role", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num4, NONE)])
            .wait(10)
            .press(&[
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::Enter, NONE),
            ])
            .wait(10)
            // The answers for a party outside India are below the fold, as the mock scrolls to
            // them; "Other income" is the one option no other list of the form has.
            .click_named_scrolling("Other income", "Not an individual")
            .expect("TDS and TCS", None),
        // Round s62: the same form with Yes chosen in the 2023-24 specified-person list, by its
        // list's name: the 2024-25, treaty and surcharge lists also have "Yes".
        shot("tds.role-specified", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num4, NONE)])
            .wait(10)
            .press(&[
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::Enter, NONE),
            ])
            .wait(10)
            .click_named_in_scrolling(
                "Specified person in 2023-24 (s.206AB)",
                "Yes",
                "Not an individual",
            )
            .wait(10)
            .expect("TDS and TCS", None),
        // S27: T in the TCS variant of the sample shows the TCS details, with the seller answer.
        shot("tds.tcs-details", &[palette])
            .on(Fixture::TdsTcs)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::T, NONE)])
            .wait(30)
            .press(&[(Key::Num4, NONE)])
            .wait(10)
            .expect("TDS and TCS", None),
        // Enter on the fifth ledger by name (Mula Scrap Traders) opens its TCS role form.
        shot("tds.tcs-role", &[palette])
            .on(Fixture::TdsTcs)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::T, NONE)])
            .wait(30)
            .press(&[(Key::Num4, NONE)])
            .wait(10)
            .press(&[
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::Enter, NONE),
            ])
            .wait(10)
            // The specified-person lists are below the fold, as the mock scrolls to them: both
            // (2024-25, then 2023-24) are on screen once two options read "Yes", their last.
            .scroll_until_shown("Yes", 2, "Collect at receipt")
            .expect("TDS and TCS", None),
        // Round s69: the same form for a buyer in the United Arab Emirates, scrolled to the answers a
        // sale to it needs. "No" is clicked in the surcharge-threshold list, by its caption naming
        // the financial year (the capture's 2026-27): the band list then appears. Both "No" and
        // "Yes" are also options of the permanent-establishment and specified-person lists, so the
        // click names the list.
        shot("tds.tcs-role-abroad", &[palette])
            .on(Fixture::TdsTcsAbroad)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::T, NONE)])
            .wait(30)
            .press(&[(Key::Num4, NONE)])
            .wait(10)
            .press(&[
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::Enter, NONE),
            ])
            .wait(10)
            .click_named_in_scrolling(
                "Year's sums within the first surcharge threshold, 2026-27",
                "No",
                "Collect at receipt",
            )
            .wait(10)
            .scroll_until_shown("Permanent establishment in India", 1, "Collect at receipt")
            .expect("TDS and TCS", None),
        // The September deduction paid with no challan (Ctrl+A on the payment tab), then the
        // Challans tab lists it as pending; Enter opens its challan form, typed in.
        shot("tds.challans", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num2, NONE)])
            .wait(30)
            // The payment from the bank needs its transaction type before it posts (round s32).
            .click_named("Transaction type")
            .type_text("NEFT")
            .wait(60)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            // The transaction type keeps the keyboard, so the tab is clicked, not keyed.
            .click_named("Challans")
            .wait(30)
            .expect("TDS and TCS", None),
        shot("tds.challan-reconcile", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num2, NONE)])
            .wait(30)
            // The payment from the bank needs its transaction type before it posts (round s32).
            .click_named("Transaction type")
            .type_text("NEFT")
            .wait(60)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            // The transaction type keeps the keyboard, so the tab is clicked, not keyed.
            .click_named("Challans")
            .wait(30)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .type_text("0510308")
            .press(&[(Key::Tab, NONE)])
            .type_text("00061")
            .press(&[(Key::Tab, NONE)])
            .type_text("21-11-2026")
            .wait(10)
            .expect("TDS and TCS", None),
        // Round s62: the office set to Government depositing without a challan (by book
        // entry), then the September payment posted and its challans form opened: the transfer
        // voucher's Form 24G receipt number and DDO serial number are typed in.
        shot("tds.challan-book-entry", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num4, NONE)])
            .wait(10)
            .click_named("Government")
            .wait(10)
            .scroll_until_shown("Son/daughter of", 1, "Government")
            .click_named("Without an income-tax challan")
            .wait(10)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .click_named("Stat payment")
            .wait(30)
            .click_named("Transaction type")
            .type_text("NEFT")
            .wait(60)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .click_named("Challans")
            .wait(30)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .type_text("2400118")
            .press(&[(Key::Tab, NONE)])
            .type_text("00061")
            .press(&[(Key::Tab, NONE)])
            .type_text("21-11-2026")
            .wait(10)
            .expect("TDS and TCS", None),
        shot("tds.not-enabled", &[palette])
            .on(Fixture::TdsNotEnabled)
            .query("TDS and TCS")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("TDS and TCS", None),
        // The payroll screen from the palette (S26), on the payroll sample: the tabs are keys 1 to
        // 7. The pay sheet opens on the Factory for November, the month of the newest salary; the
        // process tab on the Office's November salary, the one not yet posted.
        shot("payroll.pay-sheet", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Payroll", Some("Ravi Patil")),
        shot("payroll.pay-slip", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .seek("Ravi Patil")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Payroll", Some("Ravi Patil")),
        shot("payroll.attendance", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num3, NONE)])
            .wait(30)
            .expect("Payroll", Some("Ravi Patil")),
        // The attendance tab's vouchers (round s26, cp6): November's voucher 2 in the list.
        shot("payroll.attendance-list", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num3, NONE)])
            .wait(30)
            .expect("Payroll", Some("Ravi Patil")),
        // Alt+C: voucher 3 of 31-12-2026, Ravi Patil and Arjun Rao each 31 days Present.
        attendance_voucher("payroll.attendance-voucher")
            .click_named("Employee")
            .wait(5)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .click_named("Attendance/production type")
            .wait(5)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .click_named("Value")
            .wait(2)
            .type_text("31")
            .wait(5)
            .click_named("Employee (2)")
            .wait(5)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .click_named("Attendance/production type (2)")
            .wait(5)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .click_named("Value (2)")
            .wait(2)
            .type_text("31")
            .wait(5)
            .click_named("Narration")
            .wait(2)
            .type_text("Factory, December 2026")
            .wait(10)
            .expect_bar("Payroll", "Attendance voucher creation"),
        // Ctrl+F on the new voucher: the Factory, Present, 31 days, by employee name.
        attendance_voucher("payroll.attendance-autofill")
            .press(&[(Key::F, Modifiers::COMMAND)])
            .wait(10)
            .click_named("Employee/Group")
            .wait(5)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .click_named("Attendance/production type")
            .wait(5)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .click_named("Default value to fill")
            .wait(2)
            .type_text("31")
            .wait(10)
            .expect_bar("Payroll", "Attendance autofill"),
        // Alt+D on November's voucher, answered Y: the engine's refusal.
        shot("payroll.attendance-refused", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num3, NONE)])
            .wait(30)
            .press(&[(Key::D, Modifiers::ALT)])
            .wait(5)
            .press(&[(Key::Y, NONE)])
            .wait(30)
            .expect("Payroll", Some("Ravi Patil")),
        shot("payroll.process", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num4, NONE)])
            .wait(30)
            .expect_in("Payroll", "Process salary", "Meera Shah"),
        // The process tab's To typed as 15-11-2026 (round s26, cp7): the engine refuses a period
        // that is not one calendar month.
        shot("payroll.process-dates", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num4, NONE)])
            .wait(30)
            .click_named("To")
            .wait(5)
            .press(&[(Key::End, NONE)])
            .press(&[(Key::Backspace, NONE); 10])
            .type_text("15-11-2026")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_in("Payroll", "Process salary", "Process salary"),
        // F4 on the pay slip lists the employees (round s26, cp7).
        shot("payroll.pick-employee", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num2, NONE)])
            .wait(30)
            .press(&[(Key::F4, NONE)])
            .wait(10)
            .expect_in("Payroll", "Employees", "Ravi Patil"),
        // Alt+F2 on the attendance tab lists the months (round s26, cp7).
        shot("payroll.pick-month", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num3, NONE)])
            .wait(30)
            .press(&[(Key::F2, Modifiers::ALT)])
            .wait(10)
            .expect_in("Payroll", "Months", "Ravi Patil"),
        shot("payroll.statutory", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num5, NONE)])
            .wait(30)
            .expect("Payroll", Some("Ravi Patil")),
        // S26 24Q: quarter 2 with the sample's salary tax payments 4 to 6 and their challans.
        shot("payroll.income-tax", &[palette])
            .on(Fixture::PayrollFiled)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num6, NONE)])
            .wait(30)
            .expect_in("Payroll", "Income tax", "Meera Shah"),
        // Q to quarter 3, Alt+C: the payment of October's pending tax.
        // As the salary tax payment opens: no transaction type, so no total (round s32).
        shot("payroll.salary-tax-pay-no-mode", &[palette])
            .on(Fixture::PayrollFiled)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num6, NONE)])
            .wait(30)
            .press(&[(Key::Q, NONE)])
            .wait(30)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(60)
            .expect("Payroll", None),
        shot("payroll.salary-tax-pay", &[palette])
            .on(Fixture::PayrollFiled)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num6, NONE)])
            .wait(30)
            .press(&[(Key::Q, NONE)])
            .wait(30)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(30)
            .click_named("Transaction type")
            .type_text("NEFT")
            .wait(60)
            .expect("Payroll", None),
        // The same with the worker held: the engine's total is a skeleton (round s28).
        shot("payroll.salary-tax-pay-loading", &[palette])
            .on(Fixture::PayrollFiled)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num6, NONE)])
            .wait(30)
            .press(&[(Key::Q, NONE)])
            .wait(30)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(30)
            .click_named("Transaction type")
            .hold_worker()
            .type_text("NEFT")
            .wait(10)
            .expect("Payroll", None),
        // Posted with Ctrl+A, then Enter on payment 7 and its counterfoil typed.
        shot("payroll.salary-challan", &[palette])
            .on(Fixture::PayrollFiled)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num6, NONE)])
            .wait(30)
            .press(&[(Key::Q, NONE)])
            .wait(30)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(60)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .type_text("0004329")
            .press(&[(Key::Tab, NONE)])
            .type_text("00107")
            .press(&[(Key::Tab, NONE)])
            .type_text("21-11-2026")
            .press(&[(Key::Tab, NONE)])
            .type_text("0.00")
            .press(&[(Key::Tab, NONE)])
            .type_text("0.00")
            .wait(10)
            .expect("Payroll", None),
        // The challan saved, then Ctrl+E: the questions the file asks, none answered.
        shot("payroll.form138", &[palette])
            .on(Fixture::PayrollFiled)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num6, NONE)])
            .wait(30)
            .press(&[(Key::Q, NONE)])
            .wait(30)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(60)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .type_text("0004329")
            .press(&[(Key::Tab, NONE)])
            .type_text("00107")
            .press(&[(Key::Tab, NONE)])
            .type_text("21-11-2026")
            .press(&[(Key::Tab, NONE)])
            .type_text("0.00")
            .press(&[(Key::Tab, NONE)])
            .type_text("0.00")
            .wait(10)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .press(&[(Key::E, Modifiers::COMMAND)])
            .wait(10)
            .expect("Payroll", None),
        // ... answered No (Enter to the pick field, Enter chooses No) and written through the
        // save dialog.
        shot("payroll.form138-written", &[palette])
            .on(Fixture::PayrollFiled)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num6, NONE)])
            .wait(30)
            .press(&[(Key::Q, NONE)])
            .wait(30)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(60)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .type_text("0004329")
            .press(&[(Key::Tab, NONE)])
            .type_text("00107")
            .press(&[(Key::Tab, NONE)])
            .type_text("21-11-2026")
            .press(&[(Key::Tab, NONE)])
            .type_text("0.00")
            .press(&[(Key::Tab, NONE)])
            .type_text("0.00")
            .wait(10)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .press(&[(Key::E, Modifiers::COMMAND)])
            .wait(10)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .script_save(SaveTarget::Form138)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .expect("Payroll", None),
        // Payment 7 posted, its challan not entered: Ctrl+E, Enter and Enter answer No, and
        // Ctrl+A is refused, naming the payment.
        shot("payroll.form138-refused", &[palette])
            .on(Fixture::PayrollFiled)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num6, NONE)])
            .wait(30)
            .press(&[(Key::Q, NONE)])
            .wait(30)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(60)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .press(&[(Key::E, Modifiers::COMMAND)])
            .wait(10)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .expect("Payroll", None),
        // The Masters tab (key 7, S26 cp1 and cp2): one kind at a time, the payroll settings first;
        // Alt+Right goes to the units (work), the employee groups and the attendance/production
        // types.
        shot("payroll.masters", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .expect("Payroll", Some("Factory")),
        shot("payroll.unit-create", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(10)
            .type_text("min")
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .type_text("Minutes")
            .wait(10)
            .expect_bar("Payroll", "Unit (work) creation"),
        shot("payroll.group-create", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(10)
            .type_text("Assembly")
            .click_named("Under")
            .wait(10)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(10)
            .expect_bar("Payroll", "Employee group creation"),
        shot("payroll.type-create", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(10)
            .type_text("Assembled pumps")
            .click_named("Attendance type")
            .wait(10)
            .press(&[(Key::ArrowDown, NONE)])
            .press(&[(Key::ArrowDown, NONE)])
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .click_named("Unit")
            .wait(10)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .expect_bar("Payroll", "Attendance/production type creation"),
        // Alt+D on the Factory group, answered Y: the engine refuses, since employees and salary
        // details use the group.
        shot("payroll.master-in-use", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::D, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::Y, NONE)])
            .wait(30)
            .expect("Payroll", Some("Factory")),
        // The employees, by name (round s26, cp3).
        shot("payroll.employee-list", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .expect("Payroll", Some("Arjun Rao")),
        // Alt+C on the employees: the name typed, the Under list open on Factory.
        shot("payroll.employee-create", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(10)
            .type_text("Sunita Kale")
            .click_named("Under")
            .wait(10)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(10)
            .expect_bar("Payroll", "Employee creation"),
        // Alt+C in the employee form's Under list (round s26, cp7): the group creation opens
        // on the fly; its save comes back to the employee form with the new group chosen.
        shot("payroll.employee-under-create", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(10)
            .type_text("Sunita Kale")
            .click_named("Under")
            .wait(10)
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(10)
            .type_text("Assembly")
            .wait(5)
            .expect_bar("Payroll", "Employee group creation"),
        // Alt+H on the employee groups (round s26, cp7): Multi Create, one row typed.
        shot("payroll.group-multi-create", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::H, Modifiers::ALT)])
            .wait(10)
            .click_named("Name of employee group")
            .wait(5)
            .type_text("Assembly")
            .wait(5)
            .expect_bar("Payroll", "Employee group multi creation"),
        // Alt+H on the employees: the four choices for every row, one row typed.
        shot("payroll.employee-multi-create", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::H, Modifiers::ALT)])
            .wait(10)
            .click_named("Employee name")
            .wait(5)
            .type_text("Sunita Kale")
            .wait(5)
            .expect_bar("Payroll", "Employee multi creation"),
        // A recorded group's name in a Multi Create row, saved: the engine's refusal names the
        // row and no row is saved.
        shot("payroll.multi-create-refused", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::H, Modifiers::ALT)])
            .wait(10)
            .click_named("Name of employee group")
            .wait(5)
            .type_text("Office")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(30)
            .expect_bar("Payroll", "Employee group multi creation"),
        // Arjun Rao altered with a PAN that is not one, and saved: the engine's refusal.
        shot("payroll.employee-refused", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::ArrowRight, Modifiers::ALT)])
            .wait(10)
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(10)
            .click_named("PAN")
            .wait(5)
            .press(&[(Key::Backspace, NONE); 3])
            .type_text("Z")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(30)
            .expect_bar("Payroll", "Employee alteration"),
        // The pay heads (round s26, cp4), the sixth kind of master: by name, with their type, group
        // and calculation type.
        pay_heads("payroll.pay-head-list").expect("Payroll", Some("Basic Pay")),
        // Ctrl+Enter on Basic Pay: on attendance, the calendar month's days present.
        pay_heads("payroll.pay-head-attendance")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(10)
            .expect_bar("Payroll", "Pay head alteration"),
        // House Rent Allowance altered to a computed value: 40% of Basic Pay from 01-04-2026, not
        // yet saved.
        pay_heads("payroll.pay-head-computed")
            .seek_by(Key::ArrowDown, NONE, "House Rent Allowance")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(10)
            .click_named("Calculation type")
            .wait(5)
            .press(&[(Key::ArrowUp, NONE)])
            .wait(2)
            .press(&[(Key::ArrowUp, NONE)])
            .wait(2)
            .press(&[(Key::ArrowUp, NONE)])
            .wait(2)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .click_named("Compute")
            .wait(5)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .click_named("Add pay head")
            .wait(5)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .click_named_scrolling("Effective from", "Rounding method")
            .wait(2)
            .type_text("01-04-2026")
            .wait(5)
            .click_named_scrolling("Slab type", "Rounding method")
            .wait(5)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .click_named_scrolling("Value", "Rounding method")
            .wait(2)
            .type_text("40")
            .wait(10)
            .expect_bar("Payroll", "Pay head alteration"),
        // Ctrl+Enter on Professional Tax: the rule pack's statement in place of the slabs.
        pay_heads("payroll.pay-head-pt")
            .seek_by(Key::ArrowDown, NONE, "Professional Tax")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(10)
            .expect_bar("Payroll", "Pay head alteration"),
        // Professional Tax changed to Flat Rate and saved: the engine's refusal.
        pay_heads("payroll.pay-head-refused")
            .seek_by(Key::ArrowDown, NONE, "Professional Tax")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(10)
            .click_named("Calculation type")
            .wait(5)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(30)
            .expect_bar("Payroll", "Pay head alteration"),
        // The salary details (round s26, cp5), the seventh kind of master: one row per revision.
        salary_details("payroll.salary-list").expect("Payroll", Some("Factory from 01-04-2026")),
        // Ctrl+Enter on the Factory's salary details: its ten lines.
        salary_details("payroll.salary-edit")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(10)
            .expect_bar("Payroll", "Salary details alteration"),
        // Alt+C: Ravi Patil's own salary details from 01-12-2026, copied from the Factory's.
        salary_details("payroll.salary-copy")
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(10)
            .click_named("Name")
            .wait(5)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::Enter, NONE)])
            .wait(5)
            .click_named("Effective from")
            .wait(2)
            .type_text("01-12-2026")
            .wait(5)
            .click_named("Copy from")
            .wait(5)
            .press(&[(Key::ArrowDown, NONE)])
            .wait(2)
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .expect_bar("Payroll", "Salary details creation"),
        // Employer ESI moved five lines up, above Professional Tax, and saved: the engine's
        // refusal, the form still open.
        salary_details("payroll.salary-refused")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(10)
            .click_named_scrolling("Pay head (10)", "Pay head (2)")
            .wait(5)
            .press(&[ESC])
            .wait(5)
            .press(&[(Key::ArrowUp, Modifiers::ALT)])
            .wait(2)
            .press(&[(Key::ArrowUp, Modifiers::ALT)])
            .wait(2)
            .press(&[(Key::ArrowUp, Modifiers::ALT)])
            .wait(2)
            .press(&[(Key::ArrowUp, Modifiers::ALT)])
            .wait(2)
            .press(&[(Key::ArrowUp, Modifiers::ALT)])
            .wait(2)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(30)
            .wheel_to_top("Pay head (5)")
            .expect_bar("Payroll", "Salary details alteration"),
        shot("payroll.settings-view", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .expect("Payroll", Some("PF rate")),
        shot("payroll.settings", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(30)
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(10)
            .expect_bar("Payroll", "Payroll settings alteration"),
        // Ctrl+Enter on the company with no payroll settings: the empty form.
        shot("payroll.settings-new", &[palette])
            .on(Fixture::PayrollNotSet)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(10)
            .expect_bar("Payroll", "Payroll settings"),
        shot("payroll.not-set", &[palette])
            .on(Fixture::PayrollNotSet)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Payroll", None),
        // F11 "Maintain Payroll" is No: the screen says so and offers only F11 and Esc.
        shot("payroll.not-maintained", &[palette])
            .on(Fixture::PayrollOff)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Payroll", None),
        // F11 on the pay sheet: the two switches, both Yes.
        shot("payroll.features", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::F11, NONE)])
            .wait(10)
            .expect_bar("Payroll", "Company features"),
        // Statutory set to No and saved while the sample's nine statutory pay heads are kept.
        shot("payroll.features-refused", &[palette])
            .on(Fixture::Payroll)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::F11, NONE)])
            .wait(10)
            .press(&[(Key::ArrowDown, NONE)])
            .press(&[(Key::Space, NONE)])
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(30)
            .expect_bar("Payroll", "Company features"),
        // Statutory off: the settings kind of the Masters tab says the settings are not offered.
        shot("payroll.statutory-off", &[palette])
            .on(Fixture::PayrollStatutoryOff)
            .query("Payroll")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num7, NONE)])
            .wait(10)
            .expect("Payroll", None),
        // Round s71: PB/0145, a saved reverse-charge purchase, opened from the day book of 21 Nov:
        // the Reverse-charge documents card, then Alt+I's form (the offered number, the dates the
        // mock types), Ctrl+A issuing it (the document opens in the print preview), a number
        // already issued, and a purchase altered after its invoice was issued. The shots do not
        // check the preview's title, which the print preview names by the voucher type.
        rcm_purchase_view("balance-sheet.voucher-rcm", Fixture::GodavariRcmDocuments)
            .expect("PB/0145", None),
        rcm_issue_form("balance-sheet.voucher-rcm-issue", "RC/26-27/0002")
            .expect_bar("PB/0145", "Voucher PB/0145"),
        rcm_issue_form("balance-sheet.voucher-rcm-issued", "RC/26-27/0002")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60),
        rcm_issue_form("balance-sheet.voucher-rcm-refused", "RC/26-27/0001")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(30)
            .expect("PB/0145", None),
        rcm_purchase_view(
            "balance-sheet.voucher-rcm-altered",
            Fixture::GodavariRcmAltered,
        )
        .expect("PB/0145", None),
        shot("gst.gstr3b", &[(Key::G, NONE), (Key::Num2, NONE)])
            .wait(60)
            .expect("GST returns", None),
        // Round s70: Alt+Y on GSTR-3B opens the payment answers form with the answers saved for
        // November (the fixture saves the mock's values). The mock's `gst.gstr3b-payment-capped`
        // and `gst.gstr3b-payment-refused` are a month over Rs 50 lakh whose credit use is over 99
        // per cent of its output tax; no fixture holds one, so they are not captured.
        shot(
            "gst.gstr3b-payment-answers",
            &[(Key::G, NONE), (Key::Num2, NONE), (Key::Y, Modifiers::ALT)],
        )
        .on(Fixture::GodavariPaymentAnswers)
        .wait(60)
        .expect_bar("GST returns", "Payment answers"),
        // Alt+U on GSTR-3B opens the unpaid purchase bills (index.html unpaidScreen). The sample
        // records no filing frequency, so the plain sample is the mock's no-filing state.
        shot(
            "gst.unpaid-bills",
            &[(Key::G, NONE), (Key::Num2, NONE), (Key::U, Modifiers::ALT)],
        )
        .on(Fixture::GodavariMonthly)
        .wait(60)
        .expect_bar("Unpaid bills", "Unpaid bills"),
        shot(
            "gst.unpaid-bills-no-filing",
            &[(Key::G, NONE), (Key::Num2, NONE), (Key::U, Modifiers::ALT)],
        )
        .wait(60)
        .expect_bar("Unpaid bills", "Unpaid bills"),
        // The mock selects G2, Nilgiri's NST/1145 (index.html:1695).
        shot("gst.recon", &[(Key::G, NONE), (Key::Num3, NONE)])
            .seek("NST/1145")
            .expect("GST returns", Some("NST/1145")),
        shot("gst.recon-empty", &[(Key::G, NONE), (Key::Num3, NONE)])
            .on(Fixture::GodavariNo2b)
            .expect("GST returns", None),
        // Ctrl+O is handed another company's 2B file: the engine refuses it and the screen says why.
        shot("gst.recon-error", &[(Key::G, NONE), (Key::Num3, NONE)])
            .on(Fixture::GodavariNo2b)
            .expect("GST returns", None)
            .script_file(ScriptedFile::TwoBForAnotherGstin)
            .press(&[(Key::O, Modifiers::COMMAND)])
            .wait(60)
            .expect("GST returns", None),
        // Alt+F2 opens the period picker on November; one step back is October, checked before
        // Enter chooses it. October's 3B was filed on 20 Nov, so its actions are final.
        shot("gst.recon-locked", &[(Key::G, NONE), (Key::Num3, NONE)])
            .expect("GST returns", None)
            .press(&[(Key::F2, Modifiers::ALT), (Key::K, NONE)])
            .expect("GST returns", Some("October 2026"))
            .press(&[(Key::Enter, NONE)])
            .seek("KP/2205")
            .expect("GST returns", Some("KP/2205")),
        // Round s66: the sample's 2B file again with SR/77 under reverse charge (Ctrl+O). The
        // actions already recorded stay; SR/77 takes none (GSTN IMS FAQ 8 and 17).
        shot(
            "gst.recon-reverse-charge",
            &[(Key::G, NONE), (Key::Num3, NONE)],
        )
        .expect("GST returns", None)
        .script_file(ScriptedFile::TwoBWithReverseChargeRecord)
        .press(&[(Key::O, Modifiers::COMMAND)])
        .wait(60)
        .seek("SR/77")
        .expect("GST returns", Some("SR/77")),
        shot("masters.ledgers", &[(Key::M, NONE)]),
        // The export state's sales ledger and buyer, altered as the party detail is: the nature
        // of transaction in the GST details, and the party's Country.
        shot("masters.export-sales-ledger", &[(Key::M, NONE)])
            .on(Fixture::GodavariExport)
            .seek("Export sales (LUT/Bond)")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .expect_in("Masters", "Ledger", "Export sales (LUT/Bond)"),
        // Round s67: the mock's `masters.deemed-export-sales-ledger`, altered the same way.
        shot("masters.deemed-export-sales-ledger", &[(Key::M, NONE)])
            .on(Fixture::GodavariDeemed)
            .seek("Sales to EOU (deemed export)")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .expect_in("Masters", "Ledger", "Sales to EOU (deemed export)"),
        // The mock's `masters.rcm-service-ledger`: GTA freight altered, its GST details with
        // "Applicable for Reverse Charge" set.
        shot("masters.rcm-service-ledger", &[(Key::M, NONE)])
            .on(Fixture::GodavariRcm)
            .seek("GTA freight")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .expect_in("Masters", "Ledger", "GTA freight"),
        // The mock's `masters.voucher-type-alter` (round s35): Alt+Right walks from Ledger to
        // Voucher type; Journal, set to print after saving, altered.
        shot(
            "masters.voucher-type-alter",
            &[(Key::M, NONE), (Key::ArrowRight, Modifiers::ALT)],
        )
        .on(Fixture::GodavariPrintAfterSave)
        .seek("Journal")
        .press(&[(Key::Enter, Modifiers::COMMAND)])
        .expect_in("Masters", "Voucher type", "Journal"),
        // Round s36: the mock's `masters.voucher-type-manual`: Payment, numbered by hand, altered;
        // the prefix, suffix, width and restart rows are hidden.
        shot(
            "masters.voucher-type-manual",
            &[(Key::M, NONE), (Key::ArrowRight, Modifiers::ALT)],
        )
        .on(Fixture::GodavariPrintAfterSave)
        .seek("Payment")
        .press(&[(Key::Enter, Modifiers::COMMAND)])
        .expect_in("Masters", "Voucher type", "Payment"),
        // Round s36: the mock's `masters.voucher-type-create`: Alt+C on Voucher types, the name
        // typed, then Sales chosen as the type of voucher, which fills the rest from Sales.
        shot("masters.voucher-type-create", &[(Key::M, NONE)])
            .seek_by(Key::ArrowRight, Modifiers::ALT, "Contra")
            .press(&[(Key::C, Modifiers::ALT)])
            .type_text("Cash Sales")
            .press(&[(Key::Enter, NONE)])
            .type_text("Sales")
            .press(&[(Key::Enter, NONE)])
            .expect_bar("Masters", "Voucher type"),
        // Round s74: the mock's `masters.uin-party` and `masters.uin-error`: a new ledger with
        // Party details on, the registration picked as UIN holder and the UIN typed.
        uin_form("masters.uin-party", "2724XYZ00123UN2"),
        uin_form("masters.uin-error", "2724XYZ0012UIN"),
        // The mock's `gst.gstr1-uin`: GSTR-1 for November with the sale to the UIN holder.
        shot("gst.gstr1-uin", &[(Key::G, NONE), (Key::Num1, NONE)])
            .wait(20)
            .on(Fixture::GodavariUin),
        shot("masters.overseas-party", &[(Key::M, NONE)])
            .on(Fixture::GodavariExport)
            .seek("Pacific Imports")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .expect_in("Masters", "Ledger", "Pacific Imports"),
        // The mock's party detail is the alter form of a bill-wise party ledger (index.html:1803).
        // The cursor goes to Shree Ganesh Traders by name, then Ctrl+Enter alters it.
        shot("masters.ledger-detail", &[(Key::M, NONE)])
            .seek("Shree Ganesh Traders")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .expect_in("Masters", "Ledger", "Shree Ganesh Traders"),
        // Alt+Right walks the kinds from Ledger; the fourth step is Stock item.
        shot(
            "masters.items",
            &[
                (Key::M, NONE),
                (Key::ArrowRight, Modifiers::ALT),
                (Key::ArrowRight, Modifiers::ALT),
                (Key::ArrowRight, Modifiers::ALT),
                (Key::ArrowRight, Modifiers::ALT),
            ],
        ),
        // The mock's new party ledger (index.html:1790-1810), typed through the real form: the
        // GSTIN's check character is right here and wrong in `masters.gstin-error`.
        jadhav_form("masters.create-ledger", "27ZZZZZ0100Z1ZP"),
        shot("keys.classic", &[palette])
            .query("Keyboard map")
            .then(&[(Key::Enter, NONE)]),
        shot("keys.standard", &[palette])
            .query("Keyboard map")
            .then(&[(Key::Enter, NONE), (Key::Num2, NONE)]),
        // Round s37: the mock's `voucher-type-pick.sales`: F8 with two active Sales types lists
        // them; and `voucher-type-pick.other`: F10 on the new invoice lists every active type.
        shot("voucher-type-pick.sales", &[(Key::F8, NONE)])
            .on(Fixture::GodavariTwoSalesTypes)
            .expect("Select voucher type", Some("Sales")),
        shot(
            "voucher-type-pick.other",
            &[(Key::F8, NONE), (Key::Enter, NONE), (Key::F10, NONE)],
        )
        .on(Fixture::GodavariTwoSalesTypes)
        .expect("Other Vouchers", Some("Contra")),
        // The mock's `keys.standard-in-use` (round s35): a company on the standard keys, its tab.
        shot("keys.standard-in-use", &[palette])
            .on(Fixture::GodavariStandardKeys)
            .query("Keyboard map")
            .then(&[(Key::Enter, NONE), (Key::Num2, NONE)]),
        // SI/0418 to Shree Ganesh Traders as the mock's default shows: three lines, the buyer's
        // order number and the narration. A blank line after the last one moves to the narration.
        three_lines(godavari_invoice(
            "sales-invoice.default",
            "Shree Ganesh",
            "27",
            "SGT/PO/1131",
        ))
        .press(&[(Key::Enter, NONE)])
        .type_text(SI_NARRATION),
        // The mock's `sales-invoice.mode-list`: the default invoice with Ctrl+H pressed; the list of
        // modes is open on Item invoice. The list's highlighted row is the cursor, so the check
        // proves the list is showing.
        three_lines(godavari_invoice(
            "sales-invoice.mode-list",
            "Shree Ganesh",
            "27",
            "SGT/PO/1131",
        ))
        .press(&[(Key::Enter, NONE)])
        .type_text(SI_NARRATION)
        .press(&[(Key::H, Modifiers::COMMAND)])
        .expect_in("Sales invoice", "Sales invoice", "Item invoice"),
        // The mock's `sales-invoice.as-voucher`: Ctrl+H, Down, Down, Enter (As voucher in the list), then the party, the Sales ledger
        // for the taxable 1,30,085.00 (25 x 3,850.00 + 67 x 505.00) and the two GST ledgers with
        // no amount typed (the engine fills them). A blank ledger ends the lines; the narration is typed.
        shot("sales-invoice.as-voucher", &[(Key::F8, NONE)])
            .on(Fixture::Godavari)
            .press(&[
                (Key::H, Modifiers::COMMAND),
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::Enter, NONE),
            ])
            .type_text("Shree Ganesh")
            .press(&[(Key::Enter, NONE)])
            .type_text("27")
            .press(&[(Key::Enter, NONE)])
            // s32: the voucher's Reference no., as the mock's head shows it.
            .type_text("SGT/PO/1131")
            .press(&[(Key::Enter, NONE)])
            .type_text("Sales")
            .press(&[(Key::Enter, NONE)])
            .type_text("130085")
            .press(&[(Key::Enter, NONE)])
            .type_text("CGST")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("SGST")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text(SI_NARRATION)
            .expect("Sales invoice", None),
        // Round s49: the mock's `sales-invoice.as-voucher-cost-centres`. The Sales ledger takes
        // cost centres, so Enter on its amount opens them: Pune 80,000.00, then Nashik offered
        // what is left, 50,085.00, and the keyboard on the empty third centre.
        shot("sales-invoice.as-voucher-cost-centres", &[(Key::F8, NONE)])
            .on(Fixture::GodavariSalesCost)
            .press(&[
                (Key::H, Modifiers::COMMAND),
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::Enter, NONE),
            ])
            .type_text("Shree Ganesh")
            .press(&[(Key::Enter, NONE)])
            .type_text("27")
            .press(&[(Key::Enter, NONE)])
            .type_text("SGT/PO/1131")
            .press(&[(Key::Enter, NONE)])
            .type_text("Sales")
            .press(&[(Key::Enter, NONE)])
            .type_text("130085")
            .press(&[(Key::Enter, NONE)])
            .type_text("Pune")
            .press(&[(Key::Enter, NONE), (Key::A, Modifiers::COMMAND)])
            .type_text("80000")
            .press(&[(Key::Enter, NONE)])
            .type_text("Nashik")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .expect("Sales invoice", None),
        // The mock's receipt: 1,00,000 from Mehta Agro into the Saptagiri account. Mehta tracks
        // bills, so the bill-wise popup opens on the amount, as the mock draws it.
        shot("receipt.default", &[(Key::F6, NONE)])
            .type_text("Saptagiri")
            .press(&[(Key::Enter, NONE)])
            .type_text("NEFT")
            // Round s53: a bank account asks Inst No. and Inst date after the Mode (round s32);
            // the mock leaves them blank.
            .press(&[(Key::Enter, NONE); 3])
            .type_text("Mehta")
            .press(&[(Key::Enter, NONE)])
            .type_text("100000")
            .press(&[(Key::Enter, NONE)]),
        // The mock's payment: 6,500 of freight from the Saptagiri account.
        shot("payment.default", &[(Key::F5, NONE)])
            .type_text("Saptagiri")
            .press(&[(Key::Enter, NONE)])
            .type_text("NEFT")
            // Round s53: a bank account asks Inst No. and Inst date after the Mode (round s32);
            // the mock leaves them blank.
            .press(&[(Key::Enter, NONE); 3])
            .type_text("Freight inward")
            .press(&[(Key::Enter, NONE)])
            .type_text("6500")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Freight, Vardhaman Logistics, LR 4471")
            // The mock stops mid-entry with the keyboard back on row 1 (narration filled):
            // Shift+Enter steps back from the narration to the amount and then to the ledger of
            // the first particular.
            .press(&[SHIFT_ENTER, SHIFT_ENTER])
            .expect("Payment", None),
        // s25: the mock's cost centres: 6,500 of freight split Pune 4,000 and Nashik 2,500, the
        // keyboard on the next, empty centre.
        shot("payment.cost-centres", &[(Key::F5, NONE)])
            .type_text("Saptagiri")
            .press(&[(Key::Enter, NONE)])
            .type_text("NEFT")
            // Round s53: a bank account asks Inst No. and Inst date after the Mode (round s32);
            // the mock leaves them blank.
            .press(&[(Key::Enter, NONE); 3])
            .type_text("Freight inward")
            .press(&[(Key::Enter, NONE)])
            .type_text("6500")
            .press(&[(Key::Enter, NONE)])
            .type_text("Pune")
            .press(&[(Key::Enter, NONE)])
            .type_text("4000")
            .press(&[(Key::Enter, NONE)])
            .type_text("Nashik")
            .press(&[(Key::Enter, NONE)])
            .type_text("2500")
            .press(&[(Key::Enter, NONE)])
            .expect("Payment", None)
            .on(Fixture::GodavariCost),
        // A payment just opened: the keyboard is on the Account, whose list holds only the cash
        // and bank ledgers (mock `payment.account-list`).
        shot("payment.account-list", &[(Key::F5, NONE)]).expect("Payment", None),
        // The mock's bill allocation: 1,50,000 to Vardhaman Logistics against VL/861.
        shot("payment.bill-wise", &[(Key::F5, NONE)])
            .type_text("Saptagiri")
            .press(&[(Key::Enter, NONE)])
            .type_text("NEFT")
            // Round s53: a bank account asks Inst No. and Inst date after the Mode (round s32);
            // the mock leaves them blank.
            .press(&[(Key::Enter, NONE); 3])
            .type_text("Vardhaman")
            .press(&[(Key::Enter, NONE)])
            .type_text("150000")
            .press(&[(Key::Enter, NONE)]),
        // The mock's overdraft: 2,50,000 from the Mulacur account takes it below zero. The mock
        // pays Nilgiri Steel Traders; Nilgiri tracks bills here, which opens the bill popup first
        // (tested in `s9_voucher_screens`), so the capture pays a ledger that does not.
        shot("payment.overdraft", &[(Key::F5, NONE)])
            .type_text("Mulacur")
            .press(&[(Key::Enter, NONE)])
            .type_text("RTGS")
            // Round s53: a bank account asks Inst No. and Inst date after the Mode (round s32);
            // the mock leaves them blank.
            .press(&[(Key::Enter, NONE); 3])
            .type_text("Nilgiri")
            .press(&[(Key::Enter, NONE)])
            .type_text("250000")
            .press(&[(Key::Enter, NONE)])
            // The bill popup opens with the first bill filled in full once the worker has sent
            // the open bills; the mock pays 2,00,000 against NST/1102 and 50,000 against NST/1145.
            .wait(120)
            // The keyboard is on the first bill's amount, which holds the offered default.
            .press(&[(Key::End, NONE)])
            .press(&[(Key::Backspace, NONE); 12])
            .type_text("200000")
            // Enter goes to the second bill, whose amount is empty.
            .press(&[(Key::Enter, NONE)])
            .type_text("50000")
            // Enter on the last bill accepts the details; Enter on the empty second line goes to
            // the narration.
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("RTGS to Nilgiri Steel Traders")
            // The mock keeps the keyboard on the first particular, as `payment.default`.
            .press(&[SHIFT_ENTER, SHIFT_ENTER])
            .expect("Payment", None),
        // Godavari has two bank accounts, so Bank Reconciliation opens the chooser first; the
        // mock's statement is Saptagiri's (the first row), so Enter on the chooser opens it.
        shot("bank-chooser.default", &[palette])
            .query("Bank Reconciliation")
            .then(&[(Key::Enter, NONE)])
            .expect_in(
                "Bank reconciliation",
                "Choose account",
                "Saptagiri Commercial Bank A/c",
            ),
        shot("bank.default", &[palette])
            .query("Bank Reconciliation")
            .then(&[(Key::Enter, NONE), (Key::Enter, NONE)]),
        // Import statement (Ctrl+O) is handed a copy of the sample's statement whose printed
        // closing balance is 640.00 too high: the engine refuses it and the screen shows why.
        shot("bank.import-error", &[palette])
            .query("Bank Reconciliation")
            .then(&[(Key::Enter, NONE)])
            .seek("Saptagiri Commercial Bank A/c")
            .press(&[(Key::Enter, NONE)])
            .expect("Bank reconciliation: Saptagiri Commercial Bank A/c", None)
            .script_file(ScriptedFile::StatementThatDoesNotAdd)
            .press(&[(Key::O, Modifiers::COMMAND)])
            .wait(60)
            .expect("Bank reconciliation: Saptagiri Commercial Bank A/c", None),
        shot("bank.brs", &[palette])
            .query("Bank Reconciliation")
            .then(&[(Key::Enter, NONE)])
            .seek("Saptagiri Commercial Bank A/c")
            .press(&[(Key::Enter, NONE)])
            .expect("Bank reconciliation: Saptagiri Commercial Bank A/c", None)
            .press(&[(Key::B, NONE)])
            .wait(30)
            .expect("Bank reconciliation: Saptagiri Commercial Bank A/c", None),
        // A on Saptagiri: the AI suggestions tab, the KSK INDORE line and its proposal card.
        shot("bank.ai-suggestions", &[palette])
            .query("Bank Reconciliation")
            .then(&[(Key::Enter, NONE)])
            .seek("Saptagiri Commercial Bank A/c")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::A, NONE)])
            .wait(10)
            .expect("Bank reconciliation: Saptagiri Commercial Bank A/c", None)
            .on(Fixture::GodavariBankAi)
            .ai_on(),
        // Ctrl+E on the Statement tab writes the reconciliation statement; the save dialog is
        // scripted to a new .csv file, so the screen says where it went.
        shot("bank.brs-exported", &[palette])
            .query("Bank Reconciliation")
            .then(&[(Key::Enter, NONE)])
            .seek("Saptagiri Commercial Bank A/c")
            .press(&[(Key::Enter, NONE)])
            .expect("Bank reconciliation: Saptagiri Commercial Bank A/c", None)
            .press(&[(Key::B, NONE)])
            .wait(30)
            .script_save(SaveTarget::WritableCsv)
            .press(&[(Key::E, Modifiers::COMMAND)])
            .wait(90)
            .expect("Bank reconciliation: Saptagiri Commercial Bank A/c", None),
        // Round s32: Alt+C on the ANNAPURNA CANTEEN line (the fifth, the mock's L05), which no
        // voucher explains: the dialog for a payment from it, with the mock's ledger typed.
        shot("bank.create-voucher", &[palette])
            .query("Bank Reconciliation")
            .then(&[(Key::Enter, NONE)])
            .seek("Saptagiri Commercial Bank A/c")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Bank reconciliation: Saptagiri Commercial Bank A/c", None)
            .press(&[
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
            ])
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(5)
            .type_text("Staff welfare"),
        // Round s48: Alt+C on the SMS ALERT line (the mock's L07), which saved rule 1 fits: the
        // same dialog with Bank charges filled in from the rule.
        shot("bank.rule-voucher", &[palette])
            .query("Bank Reconciliation")
            .then(&[(Key::Enter, NONE)])
            .seek("Saptagiri Commercial Bank A/c")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Bank reconciliation: Saptagiri Commercial Bank A/c", None)
            .press(&[
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
            ])
            .press(&[(Key::C, Modifiers::ALT)])
            .wait(5)
            .on(Fixture::GodavariBankRules),
        // Round s48: Alt+R, the saved rules (the mock's two).
        shot("bank.rules", &[palette])
            .query("Bank Reconciliation")
            .then(&[(Key::Enter, NONE)])
            .seek("Saptagiri Commercial Bank A/c")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Bank reconciliation: Saptagiri Commercial Bank A/c", None)
            .press(&[(Key::R, Modifiers::ALT)])
            .wait(20)
            .on(Fixture::GodavariBankRules),
        // Company setup (mock SCREENS.setup). The palette opens the wizard at Start; Enter goes on.
        // The true first launch: the shell as `main` builds it (`Shell::cold_start`), no company.
        shot("setup.welcome", &[]).on(Fixture::Cold),
        setup_shot("setup.company", 0),
        // Round s30 (UX review F-32): nothing is chosen for the user as the step opens.
        shot("setup.company-new", &[])
            .on(Fixture::Cold)
            .then(&[(Key::Enter, NONE)]),
        // Round s29 (UX review F-04): the State pick lists the states as "Mah" is typed.
        shot("setup.company-state-list", &[])
            .on(Fixture::Cold)
            .then(&[(Key::Enter, NONE)])
            .type_text(SETUP_NAME)
            .press(&[(Key::Tab, NONE)])
            .type_text(SETUP_TYPE)
            .press(&[(Key::Enter, NONE)])
            .type_text(SETUP_CITY)
            .press(&[(Key::Tab, NONE), (Key::Tab, NONE)])
            .type_text("Mah"),
        setup_shot("setup.features", 1),
        // Round s42: the Keyboard step is back after Features (no AI step while the release
        // carries no AI), so Backup is two Enters after Features.
        setup_shot("setup.keyboard", 2),
        setup_shot("setup.backup", 3),
        setup_shot("setup.done", 4),
        // The sample imports a statement for Saptagiri only, so the second row of the chooser (Mula
        // Valley Co-op Bank) is an account with no statement: the empty state
        // (index.html:434 "No statement imported for this account").
        shot("bank.empty", &[palette])
            .query("Bank Reconciliation")
            .then(&[(Key::Enter, NONE)])
            .seek("Mula Valley Co-op Bank, current A/c")
            .press(&[(Key::Enter, NONE)])
            .expect(
                "Bank reconciliation: Mula Valley Co-op Bank, current A/c",
                None,
            ),
        // F2 on the day book asks for one date; Ctrl+A selects the prefilled day so the typed one
        // replaces it. The capture company has no voucher on 21 Nov (index.html:1641 uses 21 Nov).
        shot("day-book.empty", &[(Key::D, NONE), (Key::F2, NONE)])
            .then(&[SELECT_ALL])
            .type_text("21-11-2026")
            .press(&[(Key::Enter, NONE)]),
        // The month tab has no key; Alt+F2 asks for a period, and 1 Nov to the shown day is the
        // month tab's period (`day_book::tab_of`).
        shot(
            "day-book.month",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .then(&[SELECT_ALL])
        .type_text("01-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("20-11-2026")
        .press(&[(Key::Enter, NONE)]),
        // From the ledger drill (balance-sheet.ledger), Ctrl+Enter opens the voucher on the cursor
        // row for display.
        debtors_voucher("balance-sheet.voucher"),
        // SI/0412 saved on the Dealer price level: the view shows the level above the narration.
        debtors_voucher("balance-sheet.voucher-price-level").on(Fixture::GodavariPricedVoucher),
        // Alt+N reads the IRP's response file for SI/0412 and records its IRN; the card shows it.
        debtors_voucher("balance-sheet.voucher-irn-recorded")
            .script_file(ScriptedFile::IrnResponse)
            .press(&[(Key::N, Modifiers::ALT)])
            .wait(20)
            .expect("SI/0412", None),
        // A response whose signed QR code names SI/0413 is refused, and nothing is recorded.
        debtors_voucher("balance-sheet.voucher-irn-refused")
            .script_file(ScriptedFile::IrnResponseForAnotherInvoice)
            .press(&[(Key::N, Modifiers::ALT)])
            .wait(20)
            .expect("SI/0412", None),
        // SI/0412 re-dated after its IRN: Voucher Information Mismatch with QR Code.
        debtors_voucher("balance-sheet.voucher-irn-mismatch").on(Fixture::GodavariIrnMismatch),
        // SI/0412's e-way bill and IRN cancelled within 24 hours.
        debtors_voucher("balance-sheet.voucher-irn-cancelled").on(Fixture::GodavariIrnCancelled),
        // The card's forms (index.html, EDOC_FORM): each opens on its Alt key with the cursor in
        // its first text box; Tab moves to the next box; a reason is chosen from its list.
        // Alt+S on an invoice with no IRN: the IRN, Ack No. and Ack Date as the mock types them.
        debtors_voucher("balance-sheet.voucher-irn-type")
            .press(&[(Key::S, Modifiers::ALT)])
            .type_text("11f8ef701fe294d4a14aad0b12457e62775d0fdc41a0acf05b74fbb2ddc47acb")
            .press(&[(Key::Tab, NONE)])
            .type_text("112610000002315")
            .press(&[(Key::Tab, NONE)])
            .type_text("14-11-2026 16:42")
            .expect("SI/0412", None),
        // Alt+Q once the IRN is recorded: Data entry mistake and the mock's remark.
        debtors_voucher("balance-sheet.voucher-irn-cancel")
            .script_file(ScriptedFile::IrnResponse)
            .press(&[(Key::N, Modifiers::ALT)])
            .wait(20)
            .press(&[(Key::Q, Modifiers::ALT)])
            .type_text("Wrong rate on line 1")
            .click_named("Reason")
            .click_named("Data entry mistake")
            .expect("SI/0412", None),
        // Alt+B on an invoice with no IRN: Road (the default), 142 km and the mock's vehicle.
        debtors_voucher("balance-sheet.voucher-ewb-partb")
            .press(&[(Key::B, Modifiers::ALT)])
            .type_text("142")
            .press(&[(Key::Tab, NONE)])
            .type_text("KA01AB1234")
            .expect("SI/0412", None),
        // Alt+J once the e-way bill is recorded (it comes with the IRP's response).
        debtors_voucher("balance-sheet.voucher-ewb-cancel")
            .script_file(ScriptedFile::IrnResponse)
            .press(&[(Key::N, Modifiers::ALT)])
            .wait(20)
            .press(&[(Key::J, Modifiers::ALT)])
            .type_text("Wrong vehicle number")
            .click_named("Reason")
            .click_named("Data entry mistake")
            .expect("SI/0412", None),
        // Alt+V: Transshipment, the remark, the place, the distance and the portal's validity.
        debtors_voucher("balance-sheet.voucher-ewb-extend")
            .script_file(ScriptedFile::IrnResponse)
            .press(&[(Key::N, Modifiers::ALT)])
            .wait(20)
            .press(&[(Key::V, Modifiers::ALT)])
            .type_text("Truck changed at Hubballi")
            .press(&[(Key::Tab, NONE)])
            .type_text("Hubballi")
            .press(&[(Key::Tab, NONE)])
            .type_text("120")
            .press(&[(Key::Tab, NONE)])
            .type_text("16-11-2026 23:59")
            .click_named("Reason")
            .click_named("Transshipment")
            .expect("SI/0412", None),
        // The e-Invoice screen from the palette, with e-invoicing from 1 Nov and SI/0412's IRN.
        shot("einvoice.default", &[palette])
            .on(Fixture::GodavariEInvoicing)
            .query("e-Invoice")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("e-Invoice", None),
        // The sample sets no e-invoicing date, so no section is shown.
        shot("einvoice.not-set", &[palette])
            .query("e-Invoice")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("e-Invoice", None),
        // Ctrl+O reads the bulk result: SI/0401 recorded, SI/0499 not in the books.
        shot("einvoice.bulk-imported", &[palette])
            .on(Fixture::GodavariEInvoicing)
            .query("e-Invoice")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .script_file(ScriptedFile::IrnBulkResult)
            .press(&[(Key::O, Modifiers::COMMAND)])
            .wait(30)
            .expect("e-Invoice", None),
        // Round s48: Space marks SI/0401 and SI/0417 (the first and third pending rows), Ctrl+E
        // opens the export card for the two.
        shot("einvoice.export", &[palette])
            .on(Fixture::GodavariEInvoicing)
            .query("e-Invoice")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Space, NONE)])
            .press(&[(Key::J, NONE), (Key::J, NONE)])
            .press(&[(Key::Space, NONE)])
            .press(&[(Key::E, Modifiers::COMMAND)])
            .expect_bar("e-Invoice", "Export for upload"),
        // The same two exported to ~/Documents/e-invoice (emptied by `main` before the shots).
        shot("einvoice.exported", &[palette])
            .on(Fixture::GodavariEInvoicing)
            .query("e-Invoice")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Space, NONE)])
            .press(&[(Key::J, NONE), (Key::J, NONE)])
            .press(&[(Key::Space, NONE)])
            .press(&[(Key::E, Modifiers::COMMAND)])
            .press(&[(Key::End, NONE)])
            .type_text("/e-invoice")
            .app(empty_einvoice_out)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(30)
            .expect("e-Invoice", None),
        // Round s50: Space marks SI/0405 (pending) and SI/0417 (its IRN recorded at 09:12 today),
        // Ctrl+E lines up one for generation and one for cancellation, with the reason and remark.
        shot("einvoice.export-cancel", &[palette])
            .on(Fixture::GodavariEInvoicingCancel)
            .query("e-Invoice")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::J, NONE), (Key::Space, NONE)])
            .press(&[(Key::J, NONE), (Key::J, NONE), (Key::Space, NONE)])
            .press(&[(Key::E, Modifiers::COMMAND)])
            .type_text("Entered twice")
            .expect_bar("e-Invoice", "Export for upload"),
        // The two exported to ~/Documents/e-invoice: the generation file and the bulk cancel file.
        shot("einvoice.exported-cancel", &[palette])
            .on(Fixture::GodavariEInvoicingCancel)
            .query("e-Invoice")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::J, NONE), (Key::Space, NONE)])
            .press(&[(Key::J, NONE), (Key::J, NONE), (Key::Space, NONE)])
            .press(&[(Key::E, Modifiers::COMMAND)])
            .type_text("Entered twice")
            .press(&[(Key::Tab, NONE), (Key::End, NONE)])
            .type_text("/e-invoice")
            .app(empty_einvoice_out)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(30)
            .expect("e-Invoice", None),
        // Ctrl+Enter opens the settings for editing.
        shot("einvoice.settings", &[palette])
            .on(Fixture::GodavariEInvoicing)
            .query("e-Invoice")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .expect_bar("e-Invoice", "e-Invoicing settings"),
        // AI and privacy stores Off (key 1, as ai-settings.off) and Esc goes back to Home.
        shot("home.ai-off", &[palette])
            .query("AI and privacy")
            .then(&[(Key::Enter, NONE), (Key::Num1, NONE), ESC]),
        // The create-ledger form (masters.create-ledger) filled by clicks, since no key opens the
        // Under list or ticks its boxes: the mock's name, Under = Sundry Debtors (the list scrolled
        // to its end, where the scroll stops, so the row is always at the same place), Party details
        // on, the mock's GSTIN with a wrong check character (index.html:1790: the check character of
        // 27ZZZZZ0100Z1Z is P, so the mock's bad GSTIN ends in 7), Bill-wise on and 30 credit days.
        jadhav_form("masters.gstin-error", "27ZZZZZ0100Z1Z7"),
        // The company step as setup.company, then the State list opened by a click (no key opens
        // it) and the mock's 24 Gujarat chosen against the GSTIN's 27. The list is scrolled to its
        // end (where the scroll stops) and back up, so 24 is always at the same row.
        setup_shot("setup.gstin-error", 0)
            .click_named("State")
            .click_named_scrolling("24 Gujarat", "01 Jammu and Kashmir")
            .expect_bar("Company setup", "Setup, step 2 of 6"),
        // The company step with Registration type set to Composition by clicks (no key opens the
        // list): the CMP-02 category, Manufacturer first, replaces the GST filing choice
        // (index.html setup.company-composition).
        setup_shot("setup.company-composition", 0)
            .click_named("Registration type")
            .click_named("Composition")
            .expect_bar("Company setup", "Setup, step 2 of 6"),
        // A company with masters and no voucher: Home as it opens (index.html home.empty).
        shot("home.empty", &[]).on(Fixture::New),
        // The worker is held, so the first refresh of the tiles never answers: the skeleton.
        shot("home.loading", &[])
            .on(Fixture::GodavariHeld)
            .expect("Home", None),
        // The company is left opening with no name known and its books behind the hold: the
        // Home skeleton under a skeleton company chip, with no lock chip.
        shot("home.loading-unnamed", &[])
            .on(Fixture::GodavariHeld)
            .open_unnamed()
            .wait(30)
            .expect("Home", None),
        // The same with the assistant on: the new company's AI tier is read behind the hold too,
        // so the AI chip is a skeleton chip, not the tier shown before.
        shot("ai.home.loading-unnamed", &[])
            .on(Fixture::GodavariHeld)
            .open_unnamed()
            .wait(30)
            .expect("Home", None)
            .ai_on(),
        // The report's request waits behind the hold: the computing card.
        shot("balance-sheet.loading", &[(Key::B, NONE)])
            .on(Fixture::GodavariHeld)
            .expect_bar("Balance sheet", "Computing"),
        // Godavari with a late sale that takes the pickaxe 30 nos below zero, so closing stock is
        // provisional (the mock's `pick: -30`).
        shot("balance-sheet.provisional", &[(Key::B, NONE)]).on(Fixture::GodavariShortStock),
        // The sample company has an opening balance on an expense ledger, which the engine's
        // profit and loss refuses (see PARITY-GAPS): the screen shows that refusal.
        shot("profit-and-loss.default", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss"),
        // The mock's `profit-and-loss.detailed`: Alt+F1 on the profit and loss opens each group.
        shot("profit-and-loss.detailed", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE), (Key::F1, Modifiers::ALT)])
            .expect_bar("Profit and loss", "Profit and loss"),
        shot("profit-and-loss.provisional", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss")
            .on(Fixture::GodavariShortStock),
        // The mock's `profit-and-loss.auto-column` (round s39): Alt+N lists None, Daily, Monthly
        // and Quarterly over the report (Daily since round s43).
        shot("profit-and-loss.auto-column", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss")
            .press(&[(Key::N, Modifiers::ALT)]),
        // `profit-and-loss.monthly-unsupported`: Monthly on the sample company, whose first
        // month the engine refuses (see PARITY-GAPS), so the refusal names that month.
        shot("profit-and-loss.monthly-unsupported", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss")
            .press(&[(Key::N, Modifiers::ALT)])
            .press(&[
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::Enter, NONE),
            ])
            .expect_bar("Profit and loss", "Profit and loss"),
        shot("trial-balance.default", &[palette])
            .query("Trial Balance")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Trial balance", "Trial balance"),
        // The mock's `trial-balance.auto-column` and `.monthly` (round s41): Alt+N lists None,
        // Daily, Monthly and Quarterly; Monthly sets a Debit and Credit pair under each month of the
        // period (the mock shows Aug to Nov of a what-if; the sample's period is the whole year).
        shot("trial-balance.auto-column", &[palette])
            .query("Trial Balance")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Trial balance", "Trial balance")
            .press(&[(Key::N, Modifiers::ALT)]),
        shot("trial-balance.monthly", &[palette])
            .query("Trial Balance")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Trial balance", "Trial balance")
            .press(&[(Key::N, Modifiers::ALT)])
            .press(&[
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::Enter, NONE),
            ])
            .expect_bar("Trial balance", "Trial balance"),
        // Round s44: Daily, a Debit and Credit pair under each day of the period (the mock shows
        // 1 Aug onwards of its what-if; the sample's period is the whole year), scrolled sideways.
        shot("trial-balance.daily", &[palette])
            .query("Trial Balance")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Trial balance", "Trial balance")
            .press(&[(Key::N, Modifiers::ALT)])
            .press(&[(Key::ArrowDown, NONE), (Key::Enter, NONE)])
            .wait(60)
            .expect_bar("Trial balance", "Trial balance"),
        shot("outstanding.receivables", &[palette])
            .query("Bills receivable")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Bills receivable", "Bills receivable"),
        shot("outstanding.payables", &[palette])
            .query("Bills payable")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Bills payable", "Bills payable"),
        shot("stock-summary.default", &[palette])
            .query("Stock Summary")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Stock summary", "Stock summary"),
        // Round s25: the mock's `sales-invoice.godown-allocation`. In a company with two godowns
        // each item opens Stock Item Allocations; the third line has Main Location 30 typed and
        // the keyboard on the empty second row, the godown list open.
        godown_line(
            godown_line(
                godavari_invoice("sales-invoice.godown-allocation", "Shree Ganesh", "27", ""),
                "Drip lateral",
                "Main",
                "25",
                "3850",
            ),
            "Brass nozzle",
            "Main",
            "67",
            "505",
        )
        .type_text("Hand sprayer")
        .press(&[(Key::Enter, NONE)])
        .type_text("Main")
        .press(&[(Key::Enter, NONE)])
        .type_text("30")
        .press(&[(Key::Enter, NONE)])
        .expect("Sales invoice", None)
        .on(Fixture::GodavariGodowns),
        // Round s47: the mock's `sales-invoice.cost-centres`. The Sales ledger takes cost centres:
        // the end of each line opens its cost centres. The first line goes all to Pune; the
        // second is split 20,000.00 to Pune and what is left to Nashik, and the keyboard is on
        // the empty third centre.
        invoice_line(
            invoice_line(
                godavari_invoice("sales-invoice.cost-centres", "Shree Ganesh", "27", ""),
                "Drip lateral",
                "25",
                "3850",
            )
            .type_text("Pune")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE), (Key::Enter, NONE)]),
            "Brass nozzle",
            "67",
            "505",
        )
        .type_text("Pune")
        .press(&[(Key::Enter, NONE), (Key::A, Modifiers::COMMAND)])
        .type_text("20000")
        .press(&[(Key::Enter, NONE)])
        .type_text("Nashik")
        .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
        .expect("Sales invoice", None)
        .on(Fixture::GodavariSalesCost),
        // Round s49: the mock's `sales-invoice.cost-category-pick`. With two cost categories the
        // popup opens on the Cost category box: the first line keeps Primary Cost Category (Enter
        // on the untouched box) and goes all to Pune; on the second, Proj is typed in the box.
        invoice_line(
            invoice_line(
                godavari_invoice("sales-invoice.cost-category-pick", "Shree Ganesh", "27", ""),
                "Drip lateral",
                "25",
                "3850",
            )
            .press(&[(Key::Enter, NONE)])
            .type_text("Pune")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE), (Key::Enter, NONE)]),
            "Brass nozzle",
            "67",
            "505",
        )
        .type_text("Proj")
        .expect("Sales invoice", None)
        .on(Fixture::GodavariSalesCostProjects),
        // Round s25: the mock's `sales-invoice.batch-allocation`. The drip kit is kept in batches:
        // its line opens Stock Item Allocations on the batch; "2610" picks KIT-2610, whose date
        // is its own, so the keyboard goes to the quantity; 3, and the second row is empty with
        // the batch list open.
        invoice_line(
            invoice_line(
                godavari_invoice("sales-invoice.batch-allocation", "Shree Ganesh", "27", ""),
                "Drip lateral",
                "25",
                "3850",
            ),
            "Brass nozzle",
            "67",
            "505",
        )
        .type_text("Drip kit")
        .press(&[(Key::Enter, NONE)])
        .type_text("2610")
        .press(&[(Key::Enter, NONE)])
        .type_text("3")
        .press(&[(Key::Enter, NONE)])
        .expect("Sales invoice", None)
        .on(Fixture::GodavariBatches),
        shot("batch-summary.default", &[palette])
            .query("Batch Summary")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Batch summary", "Batch summary")
            .on(Fixture::GodavariBatches),
        shot("godown-summary.default", &[palette])
            .query("Godown Summary")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Godown summary", "Godown summary")
            .on(Fixture::GodavariGodowns),
        shot("godown-summary.detailed", &[palette])
            .query("Godown Summary")
            .then(&[(Key::Enter, NONE), (Key::F1, Modifiers::ALT)])
            .expect_bar("Godown summary", "Godown summary")
            .on(Fixture::GodavariGodowns),
        // Round s25: the mock's `stock-journal.*`. Alt+F7 opens the stock journal from Home; each
        // side's list ends with Enter on an empty item.
        shot("stock-journal.default", &[(Key::F7, Modifiers::ALT)])
            .expect("Stock Journal", None)
            .on(Fixture::GodavariGodowns),
        journal_line(
            journal_line(
                shot("stock-journal.transfer", &[(Key::F7, Modifiers::ALT)]),
                "Drip kit",
                "Store",
                "4",
                "5400",
            )
            .press(&[(Key::Enter, NONE)]),
            "Drip kit",
            "Main",
            "4",
            "5400",
        )
        .press(&[(Key::Enter, NONE)])
        .type_text("Kits moved to the shop floor")
        .expect("Stock Journal", None)
        .on(Fixture::GodavariGodowns),
        journal_line(
            journal_line(
                journal_line(
                    shot("stock-journal.production", &[(Key::F7, Modifiers::ALT)]),
                    "Drip lateral",
                    "Main",
                    "2",
                    "3120",
                ),
                "Brass nozzle",
                "Main",
                "4",
                "395",
            )
            .press(&[(Key::Enter, NONE)]),
            "Drip kit",
            "Main",
            "1",
            "7820",
        )
        .expect("Stock Journal", None)
        .on(Fixture::GodavariGodowns),
        // Four leave and three arrive: Ctrl+A posts, and the engine's refusal is the reason shown.
        journal_line(
            journal_line(
                shot(
                    "stock-journal.validation-error",
                    &[(Key::F7, Modifiers::ALT)],
                ),
                "Drip kit",
                "Store",
                "4",
                "5400",
            )
            .press(&[(Key::Enter, NONE)]),
            "Drip kit",
            "Main",
            "3",
            "5400",
        )
        .press(&[(Key::A, Modifiers::COMMAND)])
        .wait(30)
        .expect("Stock Journal", None)
        .on(Fixture::GodavariGodowns),
        // The manufacturing journal: 2 kits work out; 3 kits leave the offcut 1,178.00 over 3 kg,
        // which the engine does not work out.
        manufacture(
            shot("stock-journal.manufacture", &[(Key::F7, Modifiers::ALT)]),
            "2",
            "360.00",
        )
        .click_named("Rate, Drip lateral 16 mm, 400 m roll")
        .expect("Stock Journal", None)
        .on(Fixture::GodavariFactory),
        manufacture(
            shot(
                "stock-journal.manufacture-unsupported",
                &[(Key::F7, Modifiers::ALT)],
            ),
            "3",
            "100.00",
        )
        .click_named("Rate, Drip lateral 16 mm, 400 m roll")
        .expect("Stock Journal", None)
        .on(Fixture::GodavariFactory),
        // The kit's BOM, picked by name; then the scrap at 100%, which the engine refuses.
        shot("bom.default", &[palette])
            .query("Bill of materials")
            .then(&[(Key::Enter, NONE)])
            .wait(10)
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .click_named("Stock item")
            .expect_bar("Bill of materials", "Bill of materials")
            .on(Fixture::GodavariFactory),
        shot("bom.validation-error", &[palette])
            .query("Bill of materials")
            .then(&[(Key::Enter, NONE)])
            .wait(10)
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .click_named("Rate (%), row 3")
            .press(&[(Key::End, NONE), (Key::Backspace, NONE)])
            .type_text("100")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .expect_bar("Bill of materials", "Bill of materials")
            .on(Fixture::GodavariFactory),
        shot("cost-centres.default", &[palette])
            .query("Cost Category Summary")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Cost category summary", "Cost centres")
            .on(Fixture::GodavariCost),
        shot("cost-centres.breakup", &[palette])
            .query("Cost Category Summary")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Cost category summary", "Cost centres")
            .seek("Pune")
            .press(&[(Key::Enter, NONE)])
            .expect("Pune", None)
            .on(Fixture::GodavariCost),
        // Round s32: the palette's Ledger Break-up row for Freight inward.
        shot("cost-centres.ledger-breakup", &[palette])
            .query("Ledger Break-up: Freight")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Ledger Break-up: Freight inward", None)
            .on(Fixture::GodavariCost),
        shot("cheque-register.default", &[palette])
            .query("Cheque Register")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Cheque register", "Cheque register")
            .on(Fixture::GodavariCheques),
        // Round s52: the mock's `contra.alter-forex`. The forex sample's contra of 12 Nov (the
        // Dollar Account Dr $500 at 82 from Saptagiri) opened from the day book; the keyboard starts
        // on line 1's ledger. The dollar amount is typed again at 83 and Saptagiri's line to match.
        shot(
            "contra.alter-forex",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .on(Fixture::GodavariForex)
        .then(&[SELECT_ALL])
        .type_text("12-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("12-11-2026")
        .press(&[(Key::Enter, NONE)])
        // The day book names the contra's row by its first ledger.
        .seek("Dollar Account")
        .press(&[(Key::Enter, NONE)])
        .wait(20)
        .expect("Contra alteration CT/0022", None)
        .press(&[(Key::Enter, NONE)])
        .press(&[(Key::Backspace, NONE); 20])
        .type_text("$500 @ 83")
        .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
        .press(&[(Key::Backspace, NONE); 20])
        .type_text("41500")
        .wait(20),
        // Round s53: the mock's `sales-invoice.alter-forex`. The export invoice of
        // `sales-invoice.forex-bills` (10 valves at $10 @ 82, bills $60 and $40 @ 82) saved as
        // SI/0419, then opened from the day book of 21 Nov.
        invoice_line(
            shot("sales-invoice.alter-forex", &[(Key::F8, NONE)])
                .on(Fixture::GodavariForexExport)
                .type_text("Gulf Agro")
                .press(&[(Key::Enter, NONE)])
                .type_text("Export sales (LUT")
                .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
                .type_text("4411207")
                .press(&[(Key::Enter, NONE)])
                .type_text("18-11-2026")
                .press(&[(Key::Enter, NONE)])
                .type_text("INNSA1")
                // round s67: the service place of supply follows, left blank for goods
                .press(&[(Key::Enter, NONE), (Key::Enter, NONE)]),
            "PVC ball valve 50",
            "10",
            "$10 @ 82",
        )
        .press(&[(Key::I, Modifiers::COMMAND)])
        .type_text("New Ref")
        .press(&[(Key::Enter, NONE)])
        .type_text("GA/0419-1")
        .press(&[(Key::Enter, NONE)])
        .type_text("$60 @ 82")
        .press(&[(Key::Enter, NONE)])
        .type_text("New Ref")
        .press(&[(Key::Enter, NONE)])
        .type_text("GA/0419-2")
        .press(&[(Key::Enter, NONE)])
        .type_text("$40 @ 82")
        .wait(60)
        .press(&[(Key::A, Modifiers::COMMAND)])
        .wait(420)
        .press(&[(Key::Escape, NONE)])
        .wait(10)
        .press(&[(Key::D, NONE), (Key::F2, Modifiers::ALT)])
        .press(&[SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Enter, NONE)])
        .seek("Gulf Agro Imports")
        .press(&[(Key::Enter, NONE)])
        .wait(20)
        .expect("Sales alteration SI/0419", None)
        // The keyboard starts on the party: Place, Account, Reference, the shipping bill's
        // number, date and port, and line 1's item come before its quantity (seven Enters).
        .press(&[(Key::Enter, NONE); 7])
        .press(&[(Key::Backspace, NONE); 6])
        .type_text("8")
        // Ctrl+I opens the bills on the first one's type: its name, then its amount.
        .press(&[(Key::I, Modifiers::COMMAND)])
        .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
        .press(&[(Key::Backspace, NONE); 12])
        .type_text("$50 @ 82")
        .press(&[(Key::Enter, NONE); 3])
        .press(&[(Key::Backspace, NONE); 12])
        .type_text("$30 @ 82")
        .wait(40),
        // Round s53: the mock's `stock-journal.alter-godowns`. Journal 2 of the fixture (the kit
        // made with its lateral line on two godowns) opened from the day book of 21 Nov: journal
        // 1 is the transfer, the first row with no name.
        shot(
            "stock-journal.alter-godowns",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .on(Fixture::GodavariStockAlter)
        .then(&[SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Enter, NONE)])
        .seek("")
        .press(&[(Key::J, NONE), (Key::Enter, NONE)])
        .wait(10)
        .expect("Stock Journal alteration 2", None)
        // The keyboard starts on line 1's item: its godown, quantity and rate, then the Store
        // Room allocation's godown and quantity (five Enters); typed from 1 to 2.
        .press(&[(Key::Enter, NONE); 5])
        .press(&[(Key::Backspace, NONE); 6])
        .type_text("2")
        .wait(20),
        // Round s53: the mock's `stock-journal.alter-alloc-rate`: journal 2 with its Store Room
        // allocation saved at its own rate.
        shot(
            "stock-journal.alter-alloc-rate",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .on(Fixture::GodavariStockAlterRate)
        .then(&[SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Enter, NONE)])
        .seek("")
        .press(&[(Key::J, NONE), (Key::Enter, NONE)])
        .wait(10)
        .expect("Stock Journal alteration 2", None)
        // On the Store Room allocation's quantity, as the mock (five Enters).
        .press(&[(Key::Enter, NONE); 5])
        .wait(20),
        // Round s53: the mock's `stock-journal.alter-mfg`: journal 3, the manufacturing journal
        // with scrap.
        shot(
            "stock-journal.alter-mfg",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .on(Fixture::GodavariStockAlter)
        .then(&[SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Enter, NONE)])
        .seek("")
        .press(&[(Key::J, NONE), (Key::J, NONE), (Key::Enter, NONE)])
        .wait(10)
        .expect("Stock Journal alteration 3", None)
        // The lateral's rate (three Enters: godown, quantity, rate) typed from 3,120.00 to 3,200.
        .press(&[(Key::Enter, NONE); 3])
        .press(&[(Key::Backspace, NONE); 10])
        .type_text("3200")
        .wait(20),
        // Round s53: the mock's `stock-journal.alter-mfg-additional`: journal 4, with the wages.
        shot(
            "stock-journal.alter-mfg-additional",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .on(Fixture::GodavariStockAlter)
        .then(&[SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("21-11-2026")
        .press(&[(Key::Enter, NONE)])
        .seek("")
        .press(&[
            (Key::J, NONE),
            (Key::J, NONE),
            (Key::J, NONE),
            (Key::Enter, NONE),
        ])
        .wait(10)
        .expect("Stock Journal alteration 4", None)
        // The lateral's rate typed to 3,200 as in `stock-journal.alter-mfg`, then seven Enters
        // (the rate, the nozzles' item, godown, quantity and rate, the empty third item, the
        // wages' ledger) reach the wages' amount, typed from 800.00 to 950.
        .press(&[(Key::Enter, NONE); 3])
        .press(&[(Key::Backspace, NONE); 10])
        .type_text("3200")
        .press(&[(Key::Enter, NONE); 7])
        .press(&[(Key::Backspace, NONE); 10])
        .type_text("950")
        .wait(20),
        // Round s53: the mock's `payment.alter-cost-categories`: PY/0319 of 20 Nov opened from the
        // day book, named by its first ledger.
        shot(
            "payment.alter-cost-categories",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .on(Fixture::GodavariCostPaid)
        .then(&[SELECT_ALL])
        .type_text("20-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("20-11-2026")
        .press(&[(Key::Enter, NONE)])
        .seek("Freight inward")
        .press(&[(Key::Enter, NONE)])
        .wait(10)
        .expect("Payment alteration PY/0319", None)
        // The keyboard starts on the account: Mode, Inst No., Inst date, Freight inward and its
        // amount (five Enters), and Enter on the amount opens the cost centres on the Cost
        // category box. Enter keeps the category and goes to Pune, Enter again to its amount;
        // Enter on that amount goes to Nashik, Enter again to its amount.
        .press(&[(Key::Enter, NONE); 6])
        .wait(10)
        .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
        .press(&[(Key::Backspace, NONE); 10])
        .type_text("4500")
        .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
        .press(&[(Key::Backspace, NONE); 10])
        .type_text("2000")
        .wait(20),
        // Unadjusted Forex Gain/Loss (s26): the mock's `forex.default`.
        shot("forex.default", &[palette])
            .query("Unadjusted Forex Gain/Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Unadjusted forex gain/loss", "Forex gain/loss")
            .on(Fixture::GodavariForex),
        // The drills of the statement (s26): the mock's `forex.ledger` and `forex.vouchers`, and the
        // report menu's receivables in a foreign currency, the mock's `forex.receivables`.
        shot("forex.ledger", &[palette])
            .query("Unadjusted Forex Gain/Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Unadjusted forex gain/loss", "Forex gain/loss")
            .seek("Gulf Agro Imports")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Ledger Forex Gain/Loss Statement: Gulf Agro Imports", None)
            .on(Fixture::GodavariForex),
        shot("forex.vouchers", &[palette])
            .query("Unadjusted Forex Gain/Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Unadjusted forex gain/loss", "Forex gain/loss")
            .seek("Gulf Agro Imports")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .seek("Gulf Agro Imports")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Ledger Vouchers: Gulf Agro Imports (forex details)", None)
            .on(Fixture::GodavariForex),
        // The export invoice in dollars printed with base and foreign totals (s26): the mock's
        // `sales-invoice.print-forex`. The switch is off when the card opens.
        shot("sales-invoice.print-forex", &[(Key::D, NONE)])
            .expect("Day book", None)
            .seek("Gulf Agro Imports")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .expect("SI/0418", None)
            .press(&[(Key::P, Modifiers::COMMAND)])
            .wait(60)
            .expect_bar("Sales invoice", "Print preview")
            .click_named("Show base & foreign currency for total")
            .click_named("Update preview")
            .wait(60)
            .on(Fixture::GodavariForexExport),
        // The next export invoice in dollars with two bill references typed in dollars (s26):
        // the mock's `sales-invoice.forex-bills`. Ctrl+I opens More details on the first bill.
        invoice_line(
            shot("sales-invoice.forex-bills", &[(Key::F8, NONE)])
                .on(Fixture::GodavariForexExport)
                .type_text("Gulf Agro")
                .press(&[(Key::Enter, NONE)])
                .type_text("Export sales (LUT")
                .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
                .type_text("4411207")
                .press(&[(Key::Enter, NONE)])
                .type_text("18-11-2026")
                .press(&[(Key::Enter, NONE)])
                .type_text("INNSA1")
                // round s67: the service place of supply follows, left blank for goods
                .press(&[(Key::Enter, NONE), (Key::Enter, NONE)]),
            "PVC ball valve 50",
            "10",
            "$10 @ 82",
        )
        .press(&[(Key::I, Modifiers::COMMAND)])
        .type_text("New Ref")
        .press(&[(Key::Enter, NONE)])
        .type_text("GA/0419-1")
        .press(&[(Key::Enter, NONE)])
        .type_text("$60 @ 82")
        .press(&[(Key::Enter, NONE)])
        .type_text("New Ref")
        .press(&[(Key::Enter, NONE)])
        .type_text("GA/0419-2")
        .press(&[(Key::Enter, NONE)])
        .type_text("$40 @ 82")
        .wait(60)
        .expect("Sales invoice", None),
        shot("forex.receivables", &[palette])
            .query("Receivables in a Foreign Currency")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Receivables in a foreign currency", None)
            .on(Fixture::GodavariForex),
        // Ratio Analysis (s26): the mock's `ratio-analysis.default`.
        shot("ratio-analysis.default", &[palette])
            .query("Ratio Analysis")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Ratio analysis", "Ratio analysis"),
        // Cash Flow and Funds Flow (s26): the mock's `cash-flow.*` and `funds-flow.*`. Enter on
        // the first month (April) opens its summary.
        shot("cash-flow.default", &[palette])
            .query("Cash Flow")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Cash flow", "Cash flow"),
        shot("cash-flow.summary", &[palette])
            .query("Cash Flow")
            .then(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .expect_bar("Cash flow summary", "Cash flow summary"),
        shot("funds-flow.default", &[palette])
            .query("Funds Flow")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Funds flow", "Funds flow"),
        shot("funds-flow.summary", &[palette])
            .query("Funds Flow")
            .then(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .expect_bar("Funds flow summary", "Funds flow summary"),
        // The currencies screen (s26): the mock's `currencies.*`, on the forex sample.
        shot("currencies.default", &[palette])
            .query("Currencies")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Currencies", "Currencies")
            .on(Fixture::GodavariForex),
        shot("currencies.new", &[palette])
            .query("Currencies")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::C, Modifiers::ALT)])
            .expect_bar("Currencies", "New currency")
            .on(Fixture::GodavariForex),
        shot("currencies.rates", &[palette])
            .query("Currencies")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .expect_bar("Currencies", "Rates of exchange")
            .on(Fixture::GodavariForex),
        shot("currencies.ledger", &[palette])
            .query("Currencies")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::L, Modifiers::ALT)])
            .expect_bar("Currencies", "Keep a ledger in a currency")
            .on(Fixture::GodavariForex),
        shot("currencies.alter", &[palette])
            .query("Currencies")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Enter, NONE)])
            .expect_bar("Currencies", "Alter currency")
            .on(Fixture::GodavariForex),
        shot("currencies.adjust", &[palette])
            .query("Currencies")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::J, Modifiers::ALT)])
            .expect_bar("Currencies", "Forex gain/loss adjustment")
            .on(Fixture::GodavariForex),
        shot("currencies.bills", &[palette])
            .query("Currencies")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::B, Modifiers::ALT)])
            .expect_bar("Currencies", "Opening bills of a ledger")
            .on(Fixture::GodavariForex),
        shot("currencies.voucher-class", &[palette])
            .query("Currencies")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::V, Modifiers::ALT)])
            .type_text("Forex Gain Or Loss")
            .press(&[(Key::Tab, NONE)])
            .type_text("Yes")
            .press(&[(Key::Tab, NONE)])
            .type_text("Forex Gain/Loss")
            .expect_bar("Currencies", "Journal voucher class")
            .on(Fixture::GodavariForex),
        // A journal of the class for forex gain/loss adjustments (s26): the mock's
        // `journal.forex-class-pick` (the class asked for first) and `journal.forex-class` (Gulf
        // Agro Imports selected; the Dollar Account, listed first, is not).
        shot("journal.forex-class-pick", &[(Key::F7, NONE)])
            .on(Fixture::GodavariForexClass)
            .wait(30)
            .expect_bar("Journal", "Journal, forex gain/loss class"),
        shot("journal.forex-class", &[(Key::F7, NONE)])
            .on(Fixture::GodavariForexClass)
            .wait(30)
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .press(&[(Key::J, NONE), (Key::Space, NONE)])
            .wait(60)
            .expect_bar("Journal", "Journal, forex gain/loss class"),
        // Round s76: the mock's `journal.rcm-adjust` and `journal.rcm-adjust-filled`. The sample
        // with the 8 and 18 Nov GTA freight bills under reverse charge (CGST and SGST 450.00 each); Alt+J
        // shows the engine's position for November, and Fill the lines puts its draft in the
        // journal. `journal.rcm-adjust-refused` has no entry: it needs a company whose
        // reverse-charge credit is blocked, and no fixture has one.
        shot("journal.rcm-adjust", &[(Key::F7, NONE)])
            .on(Fixture::GodavariRcmDocuments)
            .press(&[(Key::J, Modifiers::ALT)])
            .wait(60)
            .expect("Journal", None),
        shot("journal.rcm-adjust-filled", &[(Key::F7, NONE)])
            .on(Fixture::GodavariRcmDocuments)
            .press(&[(Key::J, Modifiers::ALT)])
            .wait(60)
            .click_named("Fill the lines")
            .wait(30)
            .expect("Journal", None),
        // Round s76: the mock's `payment.rcm-liability` and `payment.rcm-liability-filled`. The
        // November journal of `journal.rcm-adjust-filled` is saved first, so the card has
        // 450.00 + 450.00 raised; the payment is dated 5 Dec 2026 and the card's month starts as
        // November. Not run: the date is reached with F2 as the mock's Date label says.
        shot("payment.rcm-liability", &[(Key::F7, NONE)])
            .on(Fixture::GodavariRcmDocuments)
            .press(&[(Key::J, Modifiers::ALT)])
            .wait(60)
            .click_named("Fill the lines")
            .wait(30)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(420)
            .press(&[(Key::Escape, NONE)])
            .wait(10)
            .press(&[(Key::F5, NONE)])
            .type_text("Saptagiri")
            .press(&[(Key::Enter, NONE)])
            .press(&[(Key::F2, NONE), SELECT_ALL])
            .type_text("05-12-2026")
            .press(&[(Key::Enter, NONE)])
            .press(&[(Key::F, Modifiers::COMMAND)])
            .wait(60)
            .expect("Payment", None),
        shot("payment.rcm-liability-filled", &[(Key::F7, NONE)])
            .on(Fixture::GodavariRcmDocuments)
            .press(&[(Key::J, Modifiers::ALT)])
            .wait(60)
            .click_named("Fill the lines")
            .wait(30)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(420)
            .press(&[(Key::Escape, NONE)])
            .wait(10)
            .press(&[(Key::F5, NONE)])
            .type_text("Saptagiri")
            .press(&[(Key::Enter, NONE)])
            .press(&[(Key::F2, NONE), SELECT_ALL])
            .type_text("05-12-2026")
            .press(&[(Key::Enter, NONE)])
            .press(&[(Key::F, Modifiers::COMMAND)])
            .wait(60)
            .click_named("Fill the lines")
            .wait(30)
            .expect("Payment", None),
        // The cheque books screen (s25): the mock's `cheque-book.*`.
        shot("cheque-book.default", &[palette])
            .query("Cheque books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Cheque books", "Cheque books")
            .on(Fixture::GodavariChequeBook),
        shot("cheque-book.empty", &[palette])
            .query("Cheque books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Cheque books", "Cheque books"),
        shot("cheque-book.range-form", &[palette])
            .query("Cheque books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::C, Modifiers::ALT)])
            .expect_bar("Cheque books", "New cheque book")
            .on(Fixture::GodavariChequeBook),
        shot("cheque-book.layout-form", &[palette])
            .query("Cheque books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .expect_bar("Cheque books", "Cheque layout")
            .on(Fixture::GodavariChequeBook),
        shot("cheque-book.print-form", &[palette])
            .query("Cheque books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::P, Modifiers::COMMAND)])
            .expect_bar("Cheque books", "Print cheque")
            .on(Fixture::GodavariChequeBook),
        shot("cheque-book.print-refused", &[palette])
            .query("Cheque books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::P, Modifiers::COMMAND)])
            .type_text("PY/0318")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .expect_bar("Cheque books", "Print cheque")
            .on(Fixture::GodavariCheques),
        shot("cheque-book.printed", &[palette])
            .query("Cheque books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::P, Modifiers::COMMAND)])
            .type_text("PY/0318")
            .script_save(SaveTarget::ChequePdf)
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(120)
            .expect_bar("Cheque books", "Cheque books")
            .on(Fixture::GodavariChequeBook),
        shot("cheque-book.removed", &[palette])
            .query("Cheque books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::D, Modifiers::ALT)])
            .wait(60)
            .expect_bar("Cheque books", "Cheque books")
            .on(Fixture::GodavariChequeBook),
        // The budgets screen (s26): the mock's `budgets.*` and `budget-variance.default`.
        shot("budgets.default", &[palette])
            .query("Budgets")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Budgets", "Budgets")
            .on(Fixture::GodavariBudget),
        shot("budgets.empty", &[palette])
            .query("Budgets")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Budgets", "Budgets"),
        shot("budgets.budget-form", &[palette])
            .query("Budgets")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::C, Modifiers::ALT)])
            .expect_bar("Budgets", "New budget")
            .on(Fixture::GodavariBudget),
        shot("budgets.line-form", &[palette])
            .query("Budgets")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::L, Modifiers::ALT)])
            .expect_bar("Budgets", "Budget line")
            .on(Fixture::GodavariBudget),
        shot("budgets.removed", &[palette])
            .query("Budgets")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::D, Modifiers::ALT)])
            .wait(60)
            .expect_bar("Budgets", "Budgets")
            .on(Fixture::GodavariBudget),
        shot("budget-variance.default", &[palette])
            .query("Budgets")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_bar("Budget Variance", "Budget Variance")
            .on(Fixture::GodavariBudget),
        // T on the budget: the Trial Balance with the budget's columns (`budget-columns.*`).
        shot("budget-columns.trial-balance", &[palette])
            .query("Budgets")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::T, NONE)])
            .wait(60)
            .expect_bar(
                "Trial Balance (Plan 2026-27)",
                "Trial Balance (Plan 2026-27)",
            )
            .on(Fixture::GodavariBudget),
        // Enter on Indirect Expenses: its Group Summary with the same budget's columns.
        shot("budget-columns.group", &[palette])
            .query("Budgets")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::T, NONE)])
            .wait(60)
            .press(&[
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::Enter, NONE),
            ])
            .wait(60)
            .expect_bar(
                "Group Summary: Indirect Expenses: Plan 2026-27",
                "Group Summary: Indirect Expenses: Plan 2026-27",
            )
            .on(Fixture::GodavariBudget),
        // F10 on the Trial Balance: the List of Budgets (`budget-list.*`), then Enter on the
        // budget: the Trial Balance with its columns at the Trial Balance's own date.
        shot("budget-list.default", &[palette])
            .query("Trial Balance")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::F10, NONE)])
            .wait(30)
            .expect_bar("List of Budgets", "List of Budgets")
            .on(Fixture::GodavariBudget),
        shot("budget-list.empty", &[palette])
            .query("Trial Balance")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::F10, NONE)])
            .wait(30)
            .expect_bar("List of Budgets", "List of Budgets"),
        shot("budget-columns.as-at", &[palette])
            .query("Trial Balance")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::F10, NONE)])
            .wait(30)
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_bar(
                "Trial Balance (Plan 2026-27)",
                "Trial Balance (Plan 2026-27)",
            )
            .on(Fixture::GodavariBudget),
        shot("budget-columns.as-at-group", &[palette])
            .query("Trial Balance")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::F10, NONE)])
            .wait(30)
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .press(&[
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::J, NONE),
                (Key::Enter, NONE),
            ])
            .wait(60)
            .expect_bar(
                "Group Summary: Indirect Expenses: Plan 2026-27",
                "Group Summary: Indirect Expenses: Plan 2026-27",
            )
            .on(Fixture::GodavariBudget),
        // Round s25: the mock's `stock-note.*`. Alt+F8, Alt+F9, Ctrl+F6 and Ctrl+F5 open the four
        // notes from Home with the keyboard on the party.
        note_line(
            shot("stock-note.delivery-note", &[(Key::F8, Modifiers::ALT)])
                .type_text("Kisan")
                .press(&[(Key::Enter, NONE)]),
            "Drip kit",
            "",
            "Store",
            "4",
            "7200",
        )
        .expect("Delivery Note", None)
        .on(Fixture::GodavariGodowns),
        note_line(
            shot("stock-note.receipt-note", &[(Key::F9, Modifiers::ALT)])
                .type_text("Rupa")
                .press(&[(Key::Enter, NONE)]),
            "Drip kit",
            "",
            "Store",
            "6",
            "5400",
        )
        .expect("Receipt Note", None)
        .on(Fixture::GodavariGodowns),
        // The rejection's Tracking No. list: the party's delivery notes pending, from the engine.
        shot("stock-note.rejection-in", &[(Key::F6, Modifiers::COMMAND)])
            .type_text("Kisan")
            .press(&[(Key::Enter, NONE)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Rejection In", None)
            .on(Fixture::GodavariNotes),
        note_line(
            shot("stock-note.rejection-out", &[(Key::F5, Modifiers::COMMAND)])
                .type_text("Rupa")
                .press(&[(Key::Enter, NONE)]),
            "Drip kit",
            "",
            "Store",
            "2",
            "5400",
        )
        .expect("Rejection Out", None)
        .on(Fixture::GodavariNotes),
        // Another party's number: Ctrl+A posts, and the engine's refusal is the reason shown.
        note_line(
            shot(
                "stock-note.validation-error",
                &[(Key::F6, Modifiers::COMMAND)],
            )
            .type_text("Shree Ganesh")
            .press(&[(Key::Enter, NONE)]),
            "Drip kit",
            "DlvN/0001",
            "Store",
            "1",
            "7200",
        )
        .press(&[(Key::A, Modifiers::COMMAND)])
        .wait(30)
        .expect("Rejection In", None)
        .on(Fixture::GodavariNotes),
        shot("bills-pending.sales", &[palette])
            .query("Sales bills pending")
            .then(&[(Key::Enter, NONE)])
            .wait(20)
            .expect_bar("Sales bills pending", "Sales bills pending")
            .on(Fixture::GodavariNotes),
        shot("bills-pending.purchase", &[palette])
            .query("Purchase bills pending")
            .then(&[(Key::Enter, NONE)])
            .wait(20)
            .expect_bar("Purchase bills pending", "Purchase bills pending")
            .on(Fixture::GodavariNotes),
        // The invoice against DlvN/0001: the drip kit line (4 from the Store Room, End of List on
        // the empty godown, 7,200.00), then the box offers the party's number pending and a click
        // picks it.
        godavari_invoice("sales-invoice.tracking", "Kisan", "27", "")
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .type_text("Store")
            .press(&[(Key::Enter, NONE)])
            .type_text("4")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("7200")
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .click_named("Tracking No.")
            .click_named("DlvN/0001")
            .expect("Sales invoice", None)
            .on(Fixture::GodavariNotes),
        // Round s25: the mock's `physical-stock.*`. Ctrl+F7 opens the count from Home with the
        // keyboard on the first item; the drip kit's book in the Store Room is the engine's.
        shot("physical-stock.default", &[(Key::F7, Modifiers::COMMAND)])
            .wait(20)
            .expect("Physical Stock", None)
            .on(Fixture::GodavariGodowns),
        shot("physical-stock.counted", &[(Key::F7, Modifiers::COMMAND)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .type_text("Store")
            .press(&[(Key::Enter, NONE)])
            .type_text("11")
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .expect("Physical Stock", None)
            .on(Fixture::GodavariGodowns),
        // 13 counted against a book of 12: Ctrl+A posts, and the engine's refusal is shown.
        shot(
            "physical-stock.validation-error",
            &[(Key::F7, Modifiers::COMMAND)],
        )
        .type_text("Drip kit")
        .press(&[(Key::Enter, NONE)])
        .type_text("Store")
        .press(&[(Key::Enter, NONE)])
        .type_text("13")
        .press(&[(Key::Enter, NONE)])
        .wait(20)
        .press(&[(Key::A, Modifiers::COMMAND)])
        .wait(30)
        .expect("Physical Stock", None)
        .on(Fixture::GodavariGodowns),
        // Round s27: the mock's batch states, on the sample with the drip kit kept in batches
        // (KIT-2610 and KIT-2611) and one godown, so a batch item's batch comes after its item.
        // A delivery note: the batch list offers the item's batches with their Mfg dates.
        shot("stock-note.batch", &[(Key::F8, Modifiers::ALT)])
            .type_text("Kisan")
            .press(&[(Key::Enter, NONE)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .wait(20)
            .expect("Delivery Note", None)
            .on(Fixture::GodavariBatches),
        // A receipt note into a new batch number, its Mfg date typed on the line.
        shot("stock-note.batch-new", &[(Key::F9, Modifiers::ALT)])
            .type_text("Rupa")
            .press(&[(Key::Enter, NONE)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("KIT-2612")
            .press(&[(Key::Enter, NONE)])
            .type_text("18-11-2026")
            .press(&[(Key::Enter, NONE)])
            .type_text("6")
            .press(&[(Key::Enter, NONE)])
            .type_text("5400")
            .wait(20)
            .expect("Receipt Note", None)
            .on(Fixture::GodavariBatches),
        // A count by batch: 4 in KIT-2610 and 7 in KIT-2611, each book the engine's.
        shot("physical-stock.batch", &[(Key::F7, Modifiers::COMMAND)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .type_text("2610")
            .press(&[(Key::Enter, NONE)])
            .type_text("4")
            .press(&[(Key::Enter, NONE)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .type_text("2611")
            .press(&[(Key::Enter, NONE)])
            .type_text("7")
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .expect("Physical Stock", None)
            .on(Fixture::GodavariBatches),
        // A stock journal from KIT-2610 into a new batch KIT-2612, the rates typed.
        shot("stock-journal.batch", &[(Key::F7, Modifiers::ALT)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .type_text("2610")
            .press(&[(Key::Enter, NONE)])
            .type_text("3")
            .press(&[(Key::Enter, NONE)])
            .type_text("5400")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .type_text("KIT-2612")
            .press(&[(Key::Enter, NONE)])
            .type_text("21-11-2026")
            .press(&[(Key::Enter, NONE)])
            .type_text("3")
            .press(&[(Key::Enter, NONE)])
            .type_text("5400")
            .wait(20)
            .expect("Stock Journal", None)
            .on(Fixture::GodavariBatches),
        // Round s25: the mock's `order.*`. Ctrl+F8 and Ctrl+F9 open the orders from Home with the
        // keyboard on the party; the Order No. starts as the number the engine predicts.
        order_line(
            shot("order.sales-order", &[(Key::F8, Modifiers::COMMAND)])
                .type_text("Kisan")
                .press(&[(Key::Enter, NONE)]),
            "30-11-2026",
            "10",
            "7200",
        )
        .expect("Sales Order", None)
        .on(Fixture::GodavariGodowns),
        order_line(
            shot("order.purchase-order", &[(Key::F9, Modifiers::COMMAND)])
                .type_text("Rupa")
                .press(&[(Key::Enter, NONE)]),
            "28-11-2026",
            "8",
            "5400",
        )
        .expect("Purchase Order", None)
        .on(Fixture::GodavariGodowns),
        // SO/0001 is already posted: the engine refuses a second order of that number.
        shot("order.validation-error", &[(Key::F8, Modifiers::COMMAND)])
            .type_text("Kisan")
            .press(&[(Key::Enter, NONE)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .press(&[(Key::Backspace, NONE)])
            .type_text("SO/0001")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("2")
            .press(&[(Key::Enter, NONE)])
            .type_text("7200")
            .press(&[(Key::Enter, NONE)])
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(30)
            .expect("Sales Order", None)
            .on(Fixture::GodavariOrders),
        shot("order-outstanding.sales", &[palette])
            .query("Sales order outstandings")
            .then(&[(Key::Enter, NONE)])
            .wait(20)
            .expect_bar("Sales order outstandings", "Sales order outstandings")
            .on(Fixture::GodavariOrders),
        shot("order-outstanding.purchase", &[palette])
            .query("Purchase order outstandings")
            .then(&[(Key::Enter, NONE)])
            .wait(20)
            .expect_bar("Purchase order outstandings", "Purchase order outstandings")
            .on(Fixture::GodavariOrders),
        // Round s27, pre-closing (help.tallysolutions.com/pre-close-sales-order/, read
        // 2026-12-01). Alt+W on SO/0001 opens the panel, Alt+W again sets the Pre-Close Quantity
        // to the Nett Balance (6); it is changed to 2 and given a reason.
        preclose_panel(shot("order-outstanding.preclose", &[palette]))
            .expect_bar("Sales order outstandings", "Pre-close orders")
            .on(Fixture::GodavariOrders),
        // Ctrl+A: the engine keeps the 2 on SO/0001, closed on the report's date (21 Nov); the
        // list reads 10 ordered, 4 cleared, 2 pre-closed, Nett Balance 4.
        preclose_panel(shot("order-outstanding.preclosed", &[palette]))
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(40)
            .expect_bar("Sales order outstandings", "Sales order outstandings")
            .on(Fixture::GodavariOrders),
        // A second delivery note against SO/0001: 4 delivered, the other 2 pre-closed on the line.
        shot("stock-note.preclose", &[(Key::F8, Modifiers::ALT)])
            .wait(20)
            .type_text("Kisan")
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .press(&[(Key::Enter, NONE)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text("SO/0001")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Store")
            .press(&[(Key::Enter, NONE)])
            .type_text("4")
            .press(&[(Key::Enter, NONE)])
            .type_text("2")
            .press(&[(Key::Enter, NONE)])
            .type_text("Season over")
            .press(&[(Key::Enter, NONE)])
            .type_text("7200")
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .expect("Delivery Note", None)
            .on(Fixture::GodavariOrders),
        // The order opened from the day book of 18 Nov: Alt+W asks the Reason and Closed on.
        preclose_order(shot(
            "balance-sheet.voucher-preclose",
            &[(Key::D, NONE), (Key::F2, NONE)],
        ))
        .expect_bar("SO/0001", "Pre-close order")
        .on(Fixture::GodavariOrders),
        // Ctrl+A: the 6 pending on 21 Nov (10 less 4 delivered) are pre-closed on the line.
        preclose_order(shot(
            "balance-sheet.voucher-preclosed",
            &[(Key::D, NONE), (Key::F2, NONE)],
        ))
        .press(&[(Key::A, Modifiers::COMMAND)])
        .wait(40)
        .expect_bar("SO/0001", "Voucher SO/0001")
        .on(Fixture::GodavariOrders),
        // A second delivery note to the party: the Order No. list offers SO/0001, 6 still pending.
        // Round s44: Enter on the party opens the head's Order No(s) list; End of List leaves it.
        shot("stock-note.order-nos", &[(Key::F8, Modifiers::ALT)])
            .wait(20)
            .type_text("Kisan")
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .press(&[(Key::ArrowDown, NONE), (Key::Enter, NONE)])
            .wait(20)
            .expect("Delivery Note", None)
            .on(Fixture::GodavariOrders),
        shot("stock-note.against-order", &[(Key::F8, Modifiers::ALT)])
            .wait(20)
            .type_text("Kisan")
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .press(&[(Key::Enter, NONE)])
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Delivery Note", None)
            .on(Fixture::GodavariOrders),
        // The invoice against SO/0001: the drip kit line (6 from the Store Room, 7,200.00), then
        // the Order No. box offers the party's order pending and a click picks it.
        godavari_invoice("sales-invoice.against-order", "Kisan", "23", "")
            .type_text("Drip kit")
            .press(&[(Key::Enter, NONE)])
            .type_text("Store")
            .press(&[(Key::Enter, NONE)])
            .type_text("6")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("7200")
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .click_named("Order No.")
            .click_named("SO/0001")
            .expect("Sales invoice", None)
            .on(Fixture::GodavariOrders),
        // Round s25, price levels. The party's alter form: Pricing level applicable shows Dealer,
        // picked from the levels the price lists name.
        shot("masters.party-price-level", &[(Key::M, NONE)])
            .on(Fixture::GodavariPrices)
            .wait(20)
            .seek("Kisan Seva Kendra")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(20)
            .expect_in("Masters", "Ledger", "Kisan Seva Kendra"),
        // The nozzle set's alter form, with its two standard selling prices.
        shot("masters.item-standard-price", &[(Key::M, NONE)])
            .on(Fixture::GodavariPrices)
            .seek_by(Key::ArrowRight, Modifiers::ALT, "Brass nozzle set (6 pc)")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .expect_bar("Masters", "Stock item"),
        // Kisan Seva Kendra's Dealer level comes from its ledger; the rates are left for the
        // engine: 12 sprayers at the Dealer list's 1,400.00 less 2% (from 10), 20 nozzle sets at
        // the standard selling price of 1 Nov. Each wait lets the engine's rate land before Enter
        // goes on through Rate and Disc % (the discount brings that column out).
        price_level_invoice(godavari_invoice(
            "sales-invoice.price-level",
            "Kisan",
            "23",
            "",
        ))
        .expect("Sales invoice", None)
        .on(Fixture::GodavariPrices),
        // The Dealer list of the stock group Pumps and sprayers from 1 Nov 2026, prefilled.
        price_list(shot("price-list.default", &[palette]), "Dealer")
            .click_named("Price Level")
            .expect_bar("Price List", "Price list")
            .on(Fixture::GodavariPrices),
        // A level no list names yet: every item starts with an empty slab, the keyboard on the
        // sprayer's first.
        price_list(shot("price-list.new-level", &[palette]), "Wholesale")
            .click_named("From, Hand sprayer 16 L, row 1")
            .expect_bar("Price List", "Price list")
            .on(Fixture::GodavariPrices),
        // The sprayer's second slab moved to start at 5, inside the first (below 10): Ctrl+A, and
        // the engine refuses the item.
        price_list(shot("price-list.validation-error", &[palette]), "Dealer")
            .click_named("From, Hand sprayer 16 L, row 2")
            .press(&[
                (Key::End, NONE),
                (Key::Backspace, NONE),
                (Key::Backspace, NONE),
            ])
            .type_text("5")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .wait(60)
            .click_named("Less Than, Hand sprayer 16 L, row 1")
            .expect_bar("Price List", "Price list")
            .on(Fixture::GodavariPrices),
        shot("stock-summary.provisional", &[palette])
            .query("Stock Summary")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Stock summary", "Stock summary")
            .on(Fixture::GodavariShortStock),
        // The edit log has no palette row; it is the first tab of the audit screen.
        shot("audit.default", &[palette])
            .query("Integrity Certificate")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Audit", "Audit")
            .click_named("Edit log")
            .wait(30)
            .expect_bar("Audit", "Audit"),
        shot("audit.integrity", &[palette])
            .query("Integrity Certificate")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Audit", "Audit"),
        // Godavari as it is: the pickaxe has no HSN, so Table 12 needs correction. The cursor goes
        // to table 12 by its number, then one row down from the B2B tab to the B2C tab (the
        // pickaxe is on a cash sale), as the mock's `gstr1-correction` state selects the tab
        // that needs correction.
        shot("gst.gstr1-correction", &[(Key::G, NONE), (Key::Num1, NONE)])
            .seek("12")
            .press(&[(Key::J, NONE)])
            .expect("GST returns", Some("12")),
        // Fictional Pumps has a stored statement whose lines match two vouchers.
        shot("review.default", &[palette])
            .query("Review queue")
            .then(&[(Key::Enter, NONE)]),
        // Later release: the assistant's bill-photo draft beside the bank matches.
        shot("ai.review.default", &[palette])
            .query("Review queue")
            .then(&[(Key::Enter, NONE)])
            .expect("Review queue", Some("Rupa Polymers, bill RP/5521"))
            .on(Fixture::GodavariAssistant)
            .ai_on(),
        // Later release: AI and privacy on this computer, with the model file row and the log
        // holding the draft above.
        shot("ai.ai-settings.local", &[palette])
            .query("AI and privacy")
            .then(&[(Key::Enter, NONE), (Key::Num2, NONE)])
            .expect("AI and privacy", None)
            .on(Fixture::GodavariAssistant)
            .ai_on(),
        // Later release: Download the OCR models pressed, the fetcher held (mock
        // `ai.ai-settings.local-downloading`). Nothing opens a connection.
        shot("ai.ai-settings.local-downloading", &[palette])
            .query("AI and privacy")
            .then(&[(Key::Enter, NONE), (Key::Num2, NONE)])
            .expect("AI and privacy", None)
            .click_named("Download the OCR models")
            .wait(20)
            .on(Fixture::GodavariOcrHeld)
            .ai_on(),
        // Later release: the capture's reader ready (mock `ai.ai-settings.local-ready`).
        shot("ai.ai-settings.local-ready", &[palette])
            .query("AI and privacy")
            .then(&[(Key::Enter, NONE), (Key::Num2, NONE)])
            .expect("AI and privacy", None)
            .on(Fixture::GodavariOcrReady)
            .ai_on(),
        // Later release: the download pressed and the fetcher's fictional bytes refused by their
        // checksum (mock `ai.ai-settings.local-download-failed`).
        shot("ai.ai-settings.local-download-failed", &[palette])
            .query("AI and privacy")
            .then(&[(Key::Enter, NONE), (Key::Num2, NONE)])
            .expect("AI and privacy", None)
            .click_named("Download the OCR models")
            .wait(60)
            .on(Fixture::GodavariAssistant)
            .ai_on(),
        // Later release: the cloud tier with the provider described and the key in the vault.
        shot("ai.ai-settings.cloud", &[palette])
            .query("AI and privacy")
            .then(&[(Key::Enter, NONE), (Key::Num3, NONE)])
            .expect("AI and privacy", None)
            .on(Fixture::GodavariAssistant)
            .ai_on(),
        // Later release: Ctrl+Enter on the cloud panel opens the provider/key form, the key
        // field empty (mock `ai.ai-settings.cloud-edit`). The vault is the capture tool's
        // in-memory one; no key is typed and nothing is saved.
        shot("ai.ai-settings.cloud-edit", &[palette])
            .query("AI and privacy")
            .then(&[(Key::Enter, NONE), (Key::Num3, NONE)])
            .wait(20)
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(20)
            .expect_bar("AI and privacy", "Provider and key")
            .on(Fixture::GodavariAssistant)
            .ai_on(),
        // Later release: plain-words entry (mock `quick-entry.*` with `ai=on`). The sentence is
        // typed into the box, which has focus once the gate reads Ready, and Enter drafts it.
        shot("ai.quick-entry.proposal", &[palette])
            .query("Plain-words entry")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(RENT_WORDS)
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Plain-words entry", "Plain-words draft")
            .on(Fixture::GodavariWords)
            .ai_on(),
        shot("ai.quick-entry.unknown-ledger", &[palette])
            .query("Plain-words entry")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(RAMESH_WORDS)
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Plain-words entry", "Plain-words draft")
            .on(Fixture::GodavariWords)
            .ai_on(),
        shot("ai.quick-entry.loading", &[palette])
            .query("Plain-words entry")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(RENT_WORDS)
            .hold_worker()
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .expect_bar("Plain-words entry", "Plain-words entry")
            .on(Fixture::GodavariWords)
            .ai_on(),
        shot("ai.quick-entry.rejected", &[palette])
            .query("Plain-words entry")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(RENT_WORDS)
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::D, Modifiers::ALT)])
            .wait(30)
            .expect_bar("Plain-words entry", "Rejected")
            .on(Fixture::GodavariWords)
            .ai_on(),
        shot("ai.quick-entry.idle", &[palette])
            .query("Plain-words entry")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Plain-words entry", "Plain-words entry")
            .on(Fixture::GodavariWords)
            .ai_on(),
        shot("ai.quick-entry.accepted", &[palette])
            .query("Plain-words entry")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(RENT_WORDS)
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::A, Modifiers::CTRL)])
            .wait(30)
            .expect_bar("Plain-words entry", "Plain-words entry")
            .on(Fixture::GodavariWords)
            .ai_on(),
        // Later release: Ask your books (mock `ask.*` with `ai=on`).
        shot("ai.ask.idle", &[palette])
            .query("Ask your books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Ask your books", "Ask your books")
            .on(Fixture::GodavariWords)
            .ai_on(),
        shot("ai.ask.result", &[palette])
            .query("Ask your books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(OWED_QUESTION)
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Ask your books", "Ask your books")
            .on(Fixture::GodavariWords)
            .ai_on(),
        shot("ai.ask.unsupported", &[palette])
            .query("Ask your books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(FORECAST_QUESTION)
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Ask your books", "Ask your books")
            .on(Fixture::GodavariWords)
            .ai_on(),
        shot("ai.ask.failed", &[palette])
            .query("Ask your books")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(LAST_WEEK_QUESTION)
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Ask your books", "Ask your books")
            .on(Fixture::GodavariWords)
            .ai_on(),
        shot("ai.quick-entry.read-failed", &[palette])
            .query("Plain-words entry")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(CONTRA_WORDS)
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Plain-words entry", "Plain-words entry")
            .on(Fixture::GodavariWords)
            .ai_on(),
        // Later release: a bill photo to a draft purchase (mock `purchase-bill.*` with `ai=on`).
        // The path is typed into the file field, which has focus once the gate reads Ready.
        shot("ai.purchase-bill.choose", &[palette])
            .query("Purchase from bill photo")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Purchase from bill photo", "Read a bill")
            .on(Fixture::GodavariBill)
            .ai_on(),
        shot("ai.purchase-bill.reading", &[palette])
            .query("Purchase from bill photo")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(BILL_PNG)
            .hold_worker()
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .expect_bar("Purchase from bill photo", "Reading bill")
            .on(Fixture::GodavariBill)
            .ai_on(),
        shot("ai.purchase-bill.ledger-lines", &[palette])
            .query("Purchase from bill photo")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(BILL_PNG)
            .press(&[(Key::Enter, NONE)])
            .wait(40)
            .expect_bar("Purchase from bill photo", "Draft purchase")
            .on(Fixture::GodavariBill)
            .ai_on(),
        shot("ai.purchase-bill.needs-review", &[palette])
            .query("Purchase from bill photo")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(BILL_PNG)
            .press(&[(Key::Enter, NONE)])
            .wait(40)
            .expect_bar("Purchase from bill photo", "Draft purchase")
            .on(Fixture::GodavariBillOcrs)
            .ai_on(),
        shot("ai.purchase-bill.rejected", &[palette])
            .query("Purchase from bill photo")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(BILL_PNG)
            .press(&[(Key::Enter, NONE)])
            .wait(40)
            .press(&[(Key::D, Modifiers::ALT)])
            .wait(30)
            .expect_bar("Purchase from bill photo", "Rejected")
            .on(Fixture::GodavariBill)
            .ai_on(),
        shot("ai.purchase-bill.error", &[palette])
            .query("Purchase from bill photo")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(BILL_PDF)
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Purchase from bill photo", "Read a bill")
            .on(Fixture::GodavariBill)
            .ai_on(),
        // On the cloud tier nothing is sent until the person answers for the one bill.
        shot("ai.purchase-bill.cloud-send", &[palette])
            .query("Purchase from bill photo")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(BILL_PNG)
            .press(&[(Key::Enter, NONE)])
            .wait(40)
            .expect_bar("Purchase from bill photo", "Send to cloud")
            .on(Fixture::GodavariCloudBill)
            .ai_on(),
        shot("ai.purchase-bill.cloud-reading", &[palette])
            .query("Purchase from bill photo")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(BILL_PNG)
            .press(&[(Key::Enter, NONE)])
            .wait(40)
            .hold_worker()
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .expect_bar("Purchase from bill photo", "Reading bill")
            .on(Fixture::GodavariCloudBill)
            .ai_on(),
        shot("ai.purchase-bill.cloud-declined", &[palette])
            .query("Purchase from bill photo")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .type_text(BILL_PNG)
            .press(&[(Key::Enter, NONE)])
            .wait(40)
            .press(&[(Key::Escape, NONE)])
            .wait(30)
            .expect_bar("Purchase from bill photo", "Not sent")
            .on(Fixture::GodavariCloudBill)
            .ai_on(),
        // X on Nilgiri's NST/1145, the mock's G2: the question goes to the capture's provider,
        // which names the mock's cause; the card is the engine's figures in templates.
        shot("gst.recon-explain", &[(Key::G, NONE), (Key::Num3, NONE)])
            .seek("NST/1145")
            .press(&[(Key::X, NONE)])
            .wait(40)
            .expect_bar("GST returns", "Explanation")
            .on(Fixture::GodavariExplain)
            .ai_on(),
        shot(
            "gst.recon-explain-asking",
            &[(Key::G, NONE), (Key::Num3, NONE)],
        )
        .seek("NST/1145")
        .hold_worker()
        .press(&[(Key::X, NONE)])
        .wait(10)
        .expect_bar("GST returns", "Explaining")
        .on(Fixture::GodavariExplain)
        .ai_on(),
        shot("ai.quick-entry.not-installed", &[palette])
            .query("Plain-words entry")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Plain-words entry", "Plain-words entry")
            .on(Fixture::GodavariNoModel)
            .ai_on(),
        // The item list open on the first line, filtered by what is typed (index.html: type-ahead
        // over item masters).
        invoice_line(
            invoice_line(
                godavari_invoice("sales-invoice.item-list", "Shree Ganesh", "27", ""),
                "Drip lateral",
                "25",
                "3850",
            ),
            "Brass nozzle",
            "67",
            "505",
        )
        .type_text("p"),
        // A Gujarat party: the place of supply is 24, so the engine charges IGST.
        three_lines(godavari_invoice(
            "sales-invoice.gst-inter-state",
            "Mehta",
            "24",
            "",
        ))
        .press(&[(Key::Enter, NONE)]),
        // The buyer's address has no PIN code, which the e-invoice schema requires: the e-Invoice
        // cell says what is missing (the mock's `sales-invoice.einvoice-not-ready`).
        three_lines(godavari_invoice(
            "sales-invoice.einvoice-not-ready",
            "Shree Ganesh",
            "27",
            "",
        ))
        .on(Fixture::GodavariBuyerNoPin)
        .press(&[(Key::Enter, NONE)])
        .expect("Sales invoice", None),
        // An export to Pacific Imports under LUT (the mock's `sales-invoice.export`): the place
        // is not asked, the sales ledger Export sales (LUT/Bond) gives the zero-rated choice, the
        // shipping bill and port are typed after the order number, and the engine charges no
        // IGST. As for the other invoice states,
        // a blank line after the last one moves to the narration, so no item list is open.
        invoice_line(
            shot("sales-invoice.export", &[(Key::F8, NONE)])
                .on(Fixture::GodavariExport)
                .type_text("Pacific")
                .press(&[(Key::Enter, NONE)])
                .type_text("Export sales")
                .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
                .type_text("4411207")
                .press(&[(Key::Enter, NONE)])
                .type_text("21-11-2026")
                .press(&[(Key::Enter, NONE)])
                .type_text("INNSA1")
                // round s67: the service place of supply follows, left blank for goods
                .press(&[(Key::Enter, NONE), (Key::Enter, NONE)]),
            "Drip lateral",
            "25",
            "3850",
        )
        .press(&[(Key::Enter, NONE)])
        .expect("Sales invoice", None),
        // The mock's `sales-invoice.export-service` (round s67): a service to Pacific Imports
        // under LUT, no shipping bill or port, the service place of supply typed "outside" and
        // written Outside India, then 5 days at 12,000.00; the engine charges no IGST.
        invoice_line(
            shot("sales-invoice.export-service", &[(Key::F8, NONE)])
                .on(Fixture::GodavariExportService)
                .type_text("Pacific")
                .press(&[(Key::Enter, NONE)])
                .type_text("Export sales")
                .press(&[
                    (Key::Enter, NONE),
                    (Key::Enter, NONE),
                    (Key::Enter, NONE),
                    (Key::Enter, NONE),
                    (Key::Enter, NONE),
                ])
                .type_text("outside")
                .press(&[(Key::Enter, NONE)]),
            "Irrigation design",
            "5",
            "12000",
        )
        .press(&[(Key::Enter, NONE)])
        .expect("Sales invoice", None),
        // The mock's `sales-invoice.export-port-error` (round s32): the same export with a port
        // code of seven characters; Enter on it stays on the field and says why.
        shot("sales-invoice.export-port-error", &[(Key::F8, NONE)])
            .on(Fixture::GodavariExport)
            .type_text("Pacific")
            .press(&[(Key::Enter, NONE)])
            .type_text("Export sales")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("4411207")
            .press(&[(Key::Enter, NONE)])
            .type_text("21-11-2026")
            .press(&[(Key::Enter, NONE)])
            .type_text("INNSA12")
            .press(&[(Key::Enter, NONE)])
            .expect("Sales invoice", None),
        // The mock's `sales-invoice.no-gst` (round s27, index.html `plainInvoiceSheet`): a company
        // without GST, so the head asks the party, the sales ledger and the buyer's order number
        // and draws no place of supply or GSTIN. Asha Stores, Sales, no order number, then 4 claw
        // hammers at 250.00 and 6 padlocks at 180.00; the keyboard is on line 3.
        invoice_line(
            invoice_line(
                shot("sales-invoice.no-gst", &[(Key::F8, NONE)])
                    .on(Fixture::PlainTraders)
                    .expect("Sales invoice", None)
                    .type_text("Asha")
                    .press(&[(Key::Enter, NONE)])
                    .type_text("Sales")
                    .press(&[(Key::Enter, NONE), (Key::Enter, NONE)]),
                "Claw",
                "4",
                "250",
            ),
            "Steel padlock",
            "6",
            "180",
        )
        .expect("Sales invoice", None),
        // The mock's `sales-invoice.no-gst-as-voucher` (round s27, index.html `plainAsVoucherSheet`):
        // Ctrl+H, Down, Down, Enter (As voucher), then the party, an empty buyer's order number, the
        // Sales ledger for 1,500.00; the keyboard is on the next ledger line. No place of supply is
        // asked and no tax ledger is typed: the company has no GST.
        shot("sales-invoice.no-gst-as-voucher", &[(Key::F8, NONE)])
            .on(Fixture::PlainTraders)
            .expect("Sales invoice", None)
            .press(&[
                (Key::H, Modifiers::COMMAND),
                (Key::ArrowDown, NONE),
                (Key::ArrowDown, NONE),
                (Key::Enter, NONE),
            ])
            .type_text("Asha")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Sales")
            .press(&[(Key::Enter, NONE)])
            .type_text("1500")
            .press(&[(Key::Enter, NONE)])
            .expect("Sales invoice", None),
        // A cash sale: Cash has no GSTIN, so the sale is B2C.
        invoice_line(
            invoice_line(
                godavari_invoice("sales-invoice.b2c", "Cash sale", "27", ""),
                "Hand sprayer",
                "2",
                "1450",
            ),
            "Steel pick",
            "3",
            "640",
        )
        .press(&[(Key::Enter, NONE)]),
        // Line 2 has an item and its quantity is cleared again, line 3 has a name that is no item
        // (Enter refuses it, so it stays typed in the row), then Ctrl+A: the save is refused and
        // both reasons are listed. Shift+Enter goes back from line 3 to line 2's quantity.
        invoice_line(
            invoice_line(
                godavari_invoice("sales-invoice.validation-error", "Shree Ganesh", "27", ""),
                "Drip lateral",
                "25",
                "3850",
            ),
            "Brass nozzle",
            "67",
            "505",
        )
        .type_text("Drip kit deluxe")
        .press(&[
            (Key::Enter, Modifiers::SHIFT),
            (Key::Enter, Modifiers::SHIFT),
        ])
        .press(&[(Key::End, NONE)])
        .press(&[(Key::Backspace, NONE); 4])
        .press(&[(Key::A, Modifiers::COMMAND)]),
        // The mock's `sales-invoice.period-locked` (index.html `SCREENS['sales-invoice']`, state
        // period-locked): SI/0418 to Shree Ganesh Traders dated 28 Oct 2026, two lines (25 drip
        // laterals at 3,850.00 and 67 brass nozzle sets at 505.00), no order number and no
        // narration; 31 Oct is the lock date of the company. A click puts the keyboard in the date
        // (Ctrl+A is Save on this screen, so the date is cleared with End and Backspace). Enter
        // then goes on to the party, and a blank line ends the lines.
        invoice_line(
            invoice_line(
                shot("sales-invoice.period-locked", &[(Key::F8, NONE)])
                    .on(Fixture::Godavari)
                    .click_named("Date")
                    .press(&[(Key::End, NONE)])
                    .press(&[(Key::Backspace, NONE); 12])
                    .type_text("28-10-2026")
                    .press(&[(Key::Enter, NONE)])
                    .type_text("Shree Ganesh")
                    .press(&[(Key::Enter, NONE)])
                    .type_text("27")
                    .press(&[(Key::Enter, NONE)])
                    .type_text("Sales")
                    .press(&[(Key::Enter, NONE), (Key::Enter, NONE)]),
                "Drip lateral",
                "25",
                "3850",
            ),
            "Brass nozzle",
            "67",
            "505",
        )
        .press(&[(Key::Enter, NONE)]),
        // The mock's `purchase.default` (index.html:1960-1990): Nilgiri Steel Traders' bill NST/1150
        // of 21 Nov 2026, 10 HDPE pipe coils at 2,050.00 and 100 PVC ball valves at 228.40, hand
        // typed. The mock labels the place of supply "29 Karnataka, inter-state"; the engine takes
        // the place typed here (27, delivered in Maharashtra), so the tax is IGST either way.
        invoice_line(
            invoice_line(
                godavari_bill(
                    purchase_start("purchase.default"),
                    "Purchase",
                    "Nilgiri",
                    "27",
                    "Purchases",
                    "NST/1150",
                    "21-11-2026",
                ),
                "HDPE",
                "10",
                "2050",
            ),
            "PVC ball",
            "100",
            "228.40",
        )
        .press(&[(Key::Enter, NONE)])
        .type_text("Hand-typed, Nilgiri quote 19 Nov"),
        // The mock's `purchase.reverse-charge`: Deccan Roadways' bill DR/0457 of 18 Nov 2026 in
        // accounting mode (Ctrl+H, Down, Enter), GTA freight for 10,000.00; the ledger marks the
        // purchase reverse charge, so after the lines Enter asks the supply date, 21-11-2026, then
        // the narration.
        rcm_bill(purchase_start("purchase.reverse-charge").on(Fixture::GodavariRcm))
            .type_text("21-11-2026")
            .press(&[(Key::Enter, NONE)])
            .type_text(RCM_NARRATION)
            .expect("Purchase", None),
        // The mock's `purchase.reverse-charge-no-date`: the same with the supply date left empty;
        // the narration is typed and the supply date clicked again, so the engine's refusal shows.
        rcm_bill(purchase_start("purchase.reverse-charge-no-date").on(Fixture::GodavariRcm))
            .press(&[(Key::Enter, NONE)])
            .type_text(RCM_NARRATION)
            .click_named("Supply date")
            .expect("Purchase", None),
        // The mock's `purchase.reverse-charge-item`: purchase.default's head in item mode, 10 HDPE
        // pipe coils at 2,050.00, the item set "Applicable for Reverse Charge"; Enter on the blank
        // item row asks the supply date, 21-11-2026, then the narration. The engine refuses the
        // tax: no class of the pack matches HSN 3917.
        invoice_line(
            godavari_bill(
                purchase_start("purchase.reverse-charge-item").on(Fixture::GodavariRcmMore),
                "Purchase",
                "Nilgiri",
                "27",
                "Purchases",
                "NST/1150",
                "21-11-2026",
            ),
            "HDPE",
            "10",
            "2050",
        )
        .press(&[(Key::Enter, NONE)])
        .type_text("21-11-2026")
        .press(&[(Key::Enter, NONE)])
        .type_text("Hand-typed, Nilgiri quote 19 Nov")
        .expect("Purchase", None),
        // The mock's `purchase.reverse-charge-f12-yes`: the freight bill through Transport
        // charges, not set; F12 marks this purchase, the supply date now asked is clicked and
        // typed, 21-11-2026, then the narration.
        rcm_bill_through(
            purchase_start("purchase.reverse-charge-f12-yes").on(Fixture::GodavariRcmMore),
            "Transport",
        )
        .press(&[(Key::F12, NONE)])
        .click_named("Supply date")
        .type_text("21-11-2026")
        .press(&[(Key::Enter, NONE)])
        .type_text(RCM_NARRATION)
        .expect("Purchase", None),
        // The mock's `purchase.reverse-charge-f12-no`: the GTA freight bill with F12 pressed on the
        // supply date, so the mark is cleared for this purchase and no supply date is asked; the
        // narration is clicked and typed.
        rcm_bill(purchase_start("purchase.reverse-charge-f12-no").on(Fixture::GodavariRcm))
            .press(&[(Key::F12, NONE)])
            .click_named("Narration")
            .type_text(RCM_NARRATION)
            .expect("Purchase", None),
        // The mock's `purchase.no-tax-supplier` (round s75): the bill of an unregistered supplier,
        // Deccan Roadways, through the ordinary Purchases ledger, which is in no reverse-charge
        // class: no tax rows, the line that says why, and no credit; the narration is typed.
        rcm_bill_through(
            purchase_start("purchase.no-tax-supplier").on(Fixture::GodavariRcm),
            "Purchases",
        )
        .click_named("Narration")
        .type_text("Office stationery from the local shop")
        .expect("Purchase", None),
        // The mock's `purchase.no-gst` (round s27, index.html `plainInvoiceSheet`): a company
        // without GST, so the head asks the supplier's bill number and date, the supplier and the
        // purchase ledger, and draws no place of supply or GSTIN. Mehta Wholesale's bill MW/2211
        // of 18-11-2026, Purchase, 20 claw hammers at 190.00; the keyboard is on line 2.
        invoice_line(
            shot("purchase.no-gst", &[(Key::F9, NONE)])
                .on(Fixture::PlainTraders)
                .expect("Purchase", None)
                .type_text("MW/2211")
                .press(&[(Key::Enter, NONE)])
                .type_text("18-11-2026")
                .press(&[(Key::Enter, NONE)])
                .type_text("Mehta")
                .press(&[(Key::Enter, NONE)])
                .type_text("Purchase")
                .press(&[(Key::Enter, NONE)]),
            "Claw",
            "20",
            "190",
        )
        .expect("Purchase", None),
        // The mock's `purchase.validation-error`: line 1 is HDPE at 2,050.00 with the quantity
        // left out (Tab skips it; Enter on an empty quantity is refused), line 2 is a name no item
        // has, "Brass elbow 25 mm", 50 at 228.40. Ctrl+A is refused with both reasons.
        godavari_bill(
            purchase_start("purchase.validation-error"),
            "Purchase",
            "Nilgiri",
            "27",
            "Purchases",
            "NST/1150",
            "21-11-2026",
        )
        .type_text("HDPE")
        .press(&[(Key::Enter, NONE), (Key::Tab, NONE)])
        .type_text("2050")
        .press(&[(Key::Enter, NONE)])
        .type_text("Brass elbow 25 mm")
        .press(&[(Key::Tab, NONE)])
        .type_text("50")
        .press(&[(Key::Tab, NONE)])
        .type_text("228.40")
        .press(&[(Key::A, Modifiers::COMMAND)])
        .expect("Purchase", None),
        // The mock's `credit-note.default` (index.html:2004): 10 sets of brass nozzles (6 pc)
        // returned by Shree Ganesh Traders against SI/0412 of 14 Nov, at the invoiced 505.00.
        invoice_line(
            godavari_bill(
                shot("credit-note.default", &[(Key::F6, Modifiers::ALT)]).on(Fixture::Godavari),
                "Credit Note",
                "Shree Ganesh",
                "27",
                "Sales",
                "SI/0412",
                "14-11-2026",
            ),
            "Brass nozzle",
            "10",
            "505",
        )
        .press(&[(Key::Enter, NONE)])
        .type_text("Returned 10 sets, damaged in transit"),
        // STOPPED against the mock's `credit-note.validation-error` (70 returned against 67
        // invoiced): the engine has no rule that compares a return with the invoice it names, so
        // this is the app's own refusal (an item with no quantity), not the mock's error.
        invoice_line(
            godavari_bill(
                shot("credit-note.validation-error", &[(Key::F6, Modifiers::ALT)])
                    .on(Fixture::Godavari),
                "Credit Note",
                "Shree Ganesh",
                "27",
                "Sales",
                "SI/0412",
                "14-11-2026",
            ),
            "Brass nozzle",
            "10",
            "505",
        )
        .type_text("Drip lateral")
        .press(&[(Key::Enter, NONE), (Key::A, Modifiers::COMMAND)]),
        // The mock's `debit-note.default`: 2 HDPE pipe coils of Rupa Polymers' bill RP/5398
        // (15 Oct 2026) returned at the bill's 2,050.00.
        invoice_line(
            godavari_bill(
                shot("debit-note.default", &[(Key::F5, Modifiers::ALT)]).on(Fixture::Godavari),
                "Debit Note",
                "Rupa",
                "27",
                "Purchases",
                "RP/5398",
                "15-10-2026",
            ),
            "HDPE",
            "2",
            "2050",
        )
        .press(&[(Key::Enter, NONE)])
        .type_text("Returned 2 coils, cracked in transit"),
        // The mock's `debit-note.validation-error`: a second line with an item and no quantity.
        invoice_line(
            godavari_bill(
                shot("debit-note.validation-error", &[(Key::F5, Modifiers::ALT)])
                    .on(Fixture::Godavari),
                "Debit Note",
                "Rupa",
                "27",
                "Purchases",
                "RP/5398",
                "15-10-2026",
            ),
            "HDPE",
            "2",
            "2050",
        )
        .type_text("PVC ball")
        .press(&[(Key::Enter, NONE), (Key::A, Modifiers::COMMAND)]),
        // The mock's journal (`journal.default`): freight paid was booked as Purchases and is moved
        // to Freight inward, 1,840.00 on both sides. The credit line's amount is the prefilled
        // balancing one.
        shot("journal.default", &[(Key::F7, NONE)])
            .on(Fixture::Godavari)
            .type_text("Freight inward")
            .press(&[(Key::Enter, NONE)])
            .type_text("1840")
            .press(&[(Key::Enter, NONE)])
            .type_text("Purchases")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Freight inward on the Nilgiri consignment, moved from Purchases")
            .expect("Journal", None),
        // Round s38: the mock's `journal.manual-override`: Shift+Enter from the first line goes
        // back to the Voucher no. box, the prefilled number is typed over with JV/0040, and the
        // lines are entered as on `journal.default`.
        shot("journal.manual-override", &[(Key::F7, NONE)])
            .on(Fixture::GodavariJournalOverride)
            .press(&[(Key::Enter, Modifiers::SHIFT)])
            .press(&[(Key::Backspace, NONE); 12])
            .type_text("JV/0040")
            .press(&[(Key::Enter, NONE)])
            .type_text("Freight inward")
            .press(&[(Key::Enter, NONE)])
            .type_text("1840")
            .press(&[(Key::Enter, NONE)])
            .type_text("Purchases")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Freight inward on the Nilgiri consignment, moved from Purchases")
            .expect("Journal", None),
        // Round s40: the mock's `sales-invoice.manual-override`: SI/0418 as on the default, the
        // prefilled number typed over with SI/0425.
        three_lines(godavari_invoice(
            "sales-invoice.manual-override",
            "Shree Ganesh",
            "27",
            "SGT/PO/1131",
        ))
        .press(&[(Key::Enter, NONE)])
        .type_text(SI_NARRATION)
        .click_named("Voucher no.")
        .press(&[(Key::Backspace, NONE); 12])
        .type_text("SI/0425")
        .on(Fixture::GodavariJournalOverride),
        // The mock's `sales-invoice.multi-user`: the heading reads the next number with <Auto>.
        three_lines(godavari_invoice(
            "sales-invoice.multi-user",
            "Shree Ganesh",
            "27",
            "SGT/PO/1131",
        ))
        .press(&[(Key::Enter, NONE)])
        .type_text(SI_NARRATION)
        .on(Fixture::GodavariJournalMultiUser),
        // The mock's `stock-journal.manual-override` and `.multi-user`.
        shot(
            "stock-journal.manual-override",
            &[(Key::F7, Modifiers::ALT)],
        )
        .wait(20)
        .click_named("Voucher no.")
        .press(&[(Key::Backspace, NONE); 12])
        .type_text("SJ/0007")
        .expect("Stock Journal", None)
        .on(Fixture::GodavariGodownsOverride),
        shot("stock-journal.multi-user", &[(Key::F7, Modifiers::ALT)])
            .wait(20)
            .expect("Stock Journal", None)
            .on(Fixture::GodavariGodownsMultiUser),
        // The mock's `stock-note.manual-override` and `.multi-user`: the delivery note of
        // `stock-note.delivery-note`, the number typed over first so the row takes it.
        note_line(
            shot("stock-note.manual-override", &[(Key::F8, Modifiers::ALT)])
                .wait(20)
                .click_named("Voucher no.")
                .press(&[(Key::Backspace, NONE); 12])
                .type_text("4")
                .click_named("Party")
                .type_text("Kisan")
                .press(&[(Key::Enter, NONE)]),
            "Drip kit",
            "",
            "Store",
            "4",
            "7200",
        )
        .expect("Delivery Note", None)
        .on(Fixture::GodavariGodownsOverride),
        note_line(
            shot("stock-note.multi-user", &[(Key::F8, Modifiers::ALT)])
                .type_text("Kisan")
                .press(&[(Key::Enter, NONE)]),
            "Drip kit",
            "",
            "Store",
            "4",
            "7200",
        )
        .expect("Delivery Note", None)
        .on(Fixture::GodavariGodownsMultiUser),
        // The mock's `physical-stock.manual-override` and `.multi-user`.
        shot(
            "physical-stock.manual-override",
            &[(Key::F7, Modifiers::COMMAND)],
        )
        .wait(20)
        .click_named("Voucher no.")
        .press(&[(Key::Backspace, NONE); 12])
        .type_text("3")
        .expect("Physical Stock", None)
        .on(Fixture::GodavariGodownsOverride),
        shot(
            "physical-stock.multi-user",
            &[(Key::F7, Modifiers::COMMAND)],
        )
        .wait(20)
        .expect("Physical Stock", None)
        .on(Fixture::GodavariGodownsMultiUser),
        // Round s38: the mock's `journal.multi-user`: the heading reads the next number with
        // <Auto>.
        shot("journal.multi-user", &[(Key::F7, NONE)])
            .on(Fixture::GodavariJournalMultiUser)
            .type_text("Freight inward")
            .press(&[(Key::Enter, NONE)])
            .type_text("1840")
            .press(&[(Key::Enter, NONE)])
            .type_text("Purchases")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Freight inward on the Nilgiri consignment, moved from Purchases")
            .expect("Journal", None),
        // Round s29 (UX review F-09): Enter on the narration asks "Save?" first.
        shot("journal.save-ask", &[(Key::F7, NONE)])
            .on(Fixture::Godavari)
            .type_text("Freight inward")
            .press(&[(Key::Enter, NONE)])
            .type_text("1840")
            .press(&[(Key::Enter, NONE)])
            .type_text("Purchases")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Freight inward on the Nilgiri consignment, moved from Purchases")
            .press(&[(Key::Enter, NONE)])
            .expect("Journal", None),
        // The mock's `journal.tds`: a contract bill of 20,000.00 to Deccan Civil Contractors in the
        // TDS sample, and Alt+T for the engine's working.
        shot("journal.tds", &[(Key::F7, NONE)])
            .on(Fixture::Tds)
            .type_text("Contract charges")
            .press(&[(Key::Enter, NONE)])
            .type_text("20000")
            .press(&[(Key::Enter, NONE)])
            .type_text("Deccan Civil")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Shed repairs, November bill")
            .press(&[(Key::T, Modifiers::ALT)])
            .wait(60)
            .expect("Journal", None),
        // Round s52: the mock's `journal.alter-tds`. The bill of `journal.tds` saved with its TDS
        // (Ctrl+A), then opened from the day book of 21 Nov: the keyboard starts on line 1's
        // ledger; both amounts are typed down to 10,000 and the TDS card works the tax out again
        // with the saved bill left out of the year.
        shot("journal.alter-tds", &[(Key::F7, NONE)])
            .on(Fixture::Tds)
            .type_text("Contract charges")
            .press(&[(Key::Enter, NONE)])
            .type_text("20000")
            .press(&[(Key::Enter, NONE)])
            .type_text("Deccan Civil")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Shed repairs, November bill")
            .press(&[(Key::T, Modifiers::ALT)])
            .wait(60)
            .press(&[(Key::A, Modifiers::COMMAND)])
            // The save notice stays 6 s (TOAST_SECONDS); the alteration is shown after it.
            .wait(420)
            .press(&[(Key::Escape, NONE)])
            .wait(10)
            .press(&[(Key::D, NONE), (Key::F2, Modifiers::ALT)])
            .press(&[SELECT_ALL])
            .type_text("21-11-2026")
            .press(&[(Key::Tab, NONE), SELECT_ALL])
            .type_text("21-11-2026")
            .press(&[(Key::Enter, NONE)])
            .seek("Contract charges")
            .press(&[(Key::Enter, NONE)])
            .wait(10)
            .expect("Journal alteration JV/0005", None)
            .press(&[(Key::Enter, NONE)])
            .press(&[(Key::Backspace, NONE); 16])
            .type_text("10000")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .press(&[(Key::Backspace, NONE); 16])
            .type_text("10000")
            // The card is open already: a bill saved with its tax opens with the working shown
            // (Alt+T would close it). Enter leaves the amount for the next line.
            .press(&[(Key::Enter, NONE)])
            .wait(120),
        // S27: the same bill with Deccan Civil Contractors' address in the United Arab Emirates
        // and its answers given: Alt+T shows the s.195 (2025 s.393(2) Sl. 17) working.
        shot("journal.tds-abroad", &[(Key::F7, NONE)])
            .on(Fixture::TdsAbroad)
            .type_text("Contract charges")
            .press(&[(Key::Enter, NONE)])
            .type_text("20000")
            .press(&[(Key::Enter, NONE)])
            .type_text("Deccan Civil")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Shed repairs, November bill")
            .press(&[(Key::T, Modifiers::ALT)])
            .wait(60)
            .expect("Journal", None),
        // s77: the mock's `sales-invoice.tax-ledgers`: a company with an Input and an Output
        // ledger for CGST and SGST. The accounting invoice for Mula Scrap Traders asks which
        // ledger takes each head and Save waits. The chosen state
        // (`sales-invoice.tax-ledgers-chosen`) needs a click on each choice and has no entry yet.
        shot("sales-invoice.tax-ledgers", &[(Key::F8, NONE)])
            .on(Fixture::TaxLedgers)
            .type_text("Mula Scrap")
            .press(&[(Key::Enter, NONE)])
            .type_text("27")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Scrap sales")
            .press(&[(Key::Enter, NONE)])
            .type_text("50000")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .wait(60)
            .expect("Sales invoice", None),
        // s27: the mock's `sales-invoice.tcs`: F8 in the TCS variant of the TDS sample opens an
        // accounting invoice; Mula Scrap Traders buys scrap for 50,000.00 and Alt+T shows the
        // engine's TCS working.
        shot("sales-invoice.tcs", &[(Key::F8, NONE)])
            .on(Fixture::TdsTcs)
            .type_text("Mula Scrap")
            .press(&[(Key::Enter, NONE)])
            .type_text("27")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Scrap sales")
            .press(&[(Key::Enter, NONE)])
            .type_text("50000")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Mild steel offcuts, November")
            .wait(30)
            .press(&[(Key::T, Modifiers::ALT)])
            .wait(60)
            .expect("Sales invoice", None),
        // The mock's `journal.validation-error`: the credit is typed as 1,480.00 against the
        // debit of 1,840.00. The prefilled third line is deleted (Ctrl+D) and Ctrl+A is refused
        // with the difference.
        shot("journal.validation-error", &[(Key::F7, NONE)])
            .on(Fixture::Godavari)
            .type_text("Freight inward")
            .press(&[(Key::Enter, NONE)])
            .type_text("1840")
            .press(&[(Key::Enter, NONE)])
            .type_text("Purchases")
            .press(&[(Key::Enter, NONE)])
            // The prefilled amount ("1840.00") is cleared, then 1480 typed in its place.
            .wait(30)
            .press(&[(Key::End, NONE)])
            .press(&[(Key::Backspace, NONE); 8])
            .type_text("1480")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::D, Modifiers::COMMAND)])
            .press(&[(Key::A, Modifiers::COMMAND)])
            .expect("Journal", None),
        // s25: the mock's `journal.bill-wise`: freight inward of 1,840.00 credited to Vardhaman
        // Logistics. Its line opens the bill-wise details with VL/861 (on the same side, so it
        // takes no amount) and the bill is typed as a New Ref, VL/902, for the whole line; the
        // keyboard is on the next, empty reference.
        shot("journal.bill-wise", &[(Key::F7, NONE)])
            .on(Fixture::Godavari)
            .type_text("Freight inward")
            .press(&[(Key::Enter, NONE)])
            .type_text("1840")
            .press(&[(Key::Enter, NONE)])
            .type_text("Vardhaman")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            // The worker sends the open bills; the keyboard then moves to the first reference.
            .wait(120)
            .type_text("n")
            .press(&[(Key::Enter, NONE)])
            .type_text("VL/902")
            // s32: the due date or credit days come after the name (30 days, as the mock).
            .press(&[(Key::Enter, NONE)])
            .type_text("30")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .expect("Journal", None),
        // The mock's `contra.default`: 30,000.00 of cash paid into the Saptagiri account.
        shot("contra.default", &[(Key::F4, NONE)])
            .on(Fixture::Godavari)
            .type_text("Saptagiri")
            .press(&[(Key::Enter, NONE)])
            .type_text("30000")
            // Round s53: Enter on a bank line's amount opens its bank details (round s32); a
            // cash deposit slip has no number, so the type is Other (mock `contra.bank-details`).
            .press(&[(Key::Enter, NONE)])
            .type_text("Other")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Cash")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Cash deposited into the Saptagiri account")
            .expect("Contra", None),
        // The mock's `contra.forex` (s26): $500 at 82 into the Dollar Account, kept in USD.
        shot("contra.forex", &[(Key::F4, NONE)])
            .on(Fixture::GodavariForex)
            .type_text("Dollar Account")
            .press(&[(Key::Enter, NONE)])
            .type_text("$500 @ 82")
            .press(&[(Key::Enter, NONE)])
            .type_text("Saptagiri")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE)])
            // Round s53: Saptagiri is a bank with bank details, so Enter on its amount opens them
            // (round s32); the Dollar Account has none and asks nothing.
            .type_text("Other")
            .press(&[(Key::Enter, NONE), (Key::Enter, NONE), (Key::Enter, NONE)])
            .type_text("Dollars for the Gulf Agro order")
            .expect("Contra", None),
        // The mock's `contra.validation-error`: nothing picked, nothing typed, Ctrl+A.
        shot("contra.validation-error", &[(Key::F4, NONE)])
            .on(Fixture::Godavari)
            .press(&[(Key::A, Modifiers::COMMAND)])
            // A click on the narration takes the keyboard off the ledger field, so its list no
            // longer covers the notes.
            .click_named_start("Narration")
            .expect("Contra", None),
        // A blank line ends the lines; Enter on the narration asks to save.
        three_lines(godavari_invoice(
            "sales-invoice.save-confirm",
            "Shree Ganesh",
            "27",
            "SGT/PO/1131",
        ))
        .press(&[(Key::Enter, NONE)])
        .type_text(SI_NARRATION)
        .press(&[(Key::Enter, NONE)]),
        // Yes on the save question: the invoice is posted and a fresh one opens (index.html
        // sales-invoice.saved).
        three_lines(godavari_invoice(
            "sales-invoice.saved",
            "Shree Ganesh",
            "27",
            "SGT/PO/1131",
        ))
        .press(&[(Key::Enter, NONE)])
        .type_text(SI_NARRATION)
        .press(&[(Key::Enter, NONE), (Key::Enter, NONE)]),
    ]
}

/// Round S13: the states that had no app capture. Each is named by its mock state id.
fn s13_shots() -> Vec<Shot> {
    let palette = (Key::K, Modifiers::COMMAND);
    let new_tab = (Key::T, Modifiers::COMMAND);
    vec![
        // Ctrl+T with a company open: a second Home tab.
        // AI off (the AI and privacy screen, key 1), then the bank chooser and the sample's
        // Saptagiri account: exact and rule matches only.
        shot("bank.offline-ai", &[palette])
            .query("AI and privacy")
            .then(&[(Key::Enter, NONE), (Key::Num1, NONE), ESC, palette])
            .type_text("Bank Reconciliation")
            .press(&[(Key::Enter, NONE)])
            .seek("Saptagiri Commercial Bank A/c")
            .press(&[(Key::Enter, NONE)])
            .expect("Bank reconciliation: Saptagiri Commercial Bank A/c", None),
        shot("import.default", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .expect_in(
                "Import from another app",
                "Import from another app",
                "Import in one step",
            ),
        // Field and button positions are from the capture of import.default (1280 x 800).
        shot("import.validation-error", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .expect_in(
                "Import from another app",
                "Import from another app",
                "Error: enter the name of the company in the other app",
            ),
        shot("import.port-error", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("99999")
            .click_named("Company in the other app")
            .type_text("Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .expect_in(
                "Import from another app",
                "Import from another app",
                "Error: \"99999\" is not a port number (1 to 65535)",
            ),
        shot("import.running", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariHeld)
            .click_named("Company in the other app")
            .type_text("Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .wait(20)
            .expect_in("Import from another app", "Importing", "Importing..."),
        shot("import.refused", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .click_named("Company in the other app")
            .type_text("Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Import from another app", "Not supported yet: Import from the other program into this company (the company already holds data, or a period is locked. An import needs a new company file, so that nothing is merged or overwritten. Nothing was imported)"),
        shot("import.imported", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_import_server_port())
            .click_named("Company in the other app")
            .type_text("Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Import from another app", "Imported from the other program's company \"Godavari Drip & Pump Works\": 6 events committed."),
        shot("import.failed", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Company in the other app")
            .type_text("Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Import from another app", "Error: could not import \"Godavari Drip & Pump Works\" from the other app at localhost:9000: The other program is not running or not accepting connections on port 9000"),
        // S23: Enter again on books that came from the pull pulls again; nothing differs.
        shot("import.pulled-again", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_import_server_port())
            .click_named("Company in the other app")
            .type_text("Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Import from another app", "Pulled again from the other program's company \"Godavari Drip & Pump Works\": 0 changes committed. Only what differs from the books is changed."),
        // Round s46: the step-by-step path against the fake app: its companies, the pull handed
        // to the one-step import, and the check as step 5.
        shot("import.wizard-detected", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_differing_server_port())
            .click_named_scrolling("Look for a running app", "XML file")
            .wait(60)
            .expect_in("Import from another app", "Choose a company", "Godavari Drip & Pump Works"),
        shot("import.wizard-map", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_differing_server_port())
            .click_named_scrolling("Look for a running app", "XML file")
            .wait(60)
            .expect_in("Import from another app", "Choose a company", "Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Map", "What the import writes"),
        // Round s47: the read half way (held at its fourth voucher window), cancelling and
        // cancelled; and a company the map refuses.
        shot("import.wizard-pulling", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_holding_server_port())
            .click_named_scrolling("Look for a running app", "XML file")
            .wait(60)
            .expect_in("Import from another app", "Choose a company", "Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .expect_in("Import from another app", "Reading", "Reading and mapping...")
            .wait(40),
        shot("import.wizard-pull-cancelling", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_holding_server_port())
            .click_named_scrolling("Look for a running app", "XML file")
            .wait(60)
            .expect_in("Import from another app", "Choose a company", "Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .expect_in("Import from another app", "Reading", "Reading and mapping...")
            .wait(40)
            .press(&[(Key::Escape, NONE)])
            .expect_in("Import from another app", "Cancelling", "Cancelling"),
        shot("import.wizard-pull-cancelled", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_holding_server_port())
            .click_named_scrolling("Look for a running app", "XML file")
            .wait(60)
            .expect_in("Import from another app", "Choose a company", "Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .expect_in("Import from another app", "Reading", "Reading and mapping...")
            .wait(40)
            .press(&[(Key::Escape, NONE)])
            .expect_in("Import from another app", "Read cancelled", "Read cancelled"),
        shot("import.wizard-map-refused", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_refused_server_port())
            .click_named_scrolling("Look for a running app", "XML file")
            .wait(60)
            .expect_in("Import from another app", "Choose a company", "Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Map", "What the import writes"),
        // Round s47: step by step from an exported file.
        shot("import.wizard-file-chosen", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named_scrolling("Exported XML file", "XML file")
            .type_text(fake_export_file_path())
            .click_named_scrolling("Read exported file", "XML file")
            .wait(60)
            .expect_in("Import from another app", "Choose a company", "godavari-transactions.xml"),
        // Round s67: books from 1 April 2025, so Left chooses 2025-26 as the last year and the
        // period shown ends on 31 March 2026 (the mock's `import.wizard-last-year`).
        shot("import.wizard-last-year", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank2025)
            .click_named_scrolling("Exported XML file", "XML file")
            .type_text(fake_export_file_path())
            .click_named_scrolling("Read exported file", "XML file")
            .wait(60)
            .expect_in("Import from another app", "Choose a company", "godavari-transactions.xml")
            .press(&[(Key::ArrowLeft, NONE)])
            .wait(20),
        shot("import.wizard-file-imported", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named_scrolling("Exported XML file", "XML file")
            .type_text(fake_export_file_path())
            .click_named_scrolling("Read exported file", "XML file")
            .wait(60)
            .expect_in("Import from another app", "Choose a company", "godavari-transactions.xml")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Map", "What the import writes")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_bar("Import from another app", "Imported"),
        shot("import.wizard-pulled", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_differing_server_port())
            .click_named_scrolling("Look for a running app", "XML file")
            .wait(60)
            .expect_in("Import from another app", "Choose a company", "Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Map", "What the import writes")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Imported", "Imported from the other program's company \"Godavari Drip & Pump Works\": 6 events committed."),
        shot("import.wizard-reconcile", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_differing_server_port())
            .click_named_scrolling("Look for a running app", "XML file")
            .wait(60)
            .expect_in("Import from another app", "Choose a company", "Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Map", "What the import writes")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Imported", "Imported from the other program's company \"Godavari Drip & Pump Works\": 6 events committed.")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_in("Import from another app", "Check against the other app", "Check against the other program: Godavari Drip & Pump Works"),
        // S23: Alt+R with the worker held: the check never answers.
        shot("import.checking", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariHeld)
            .click_named("Company in the other app")
            .type_text("Godavari Drip & Pump Works")
            .press(&[(Key::R, Modifiers::ALT)])
            .wait(20)
            .expect_in("Import from another app", "Checking", "Checking against the other app..."),
        // S23: pulled, then checked against an app whose Cash closes at Dr 9,500.
        shot("import.checked", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_differing_server_port())
            .click_named("Company in the other app")
            .type_text("Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .expect_in("Import from another app", "Import from another app", "Imported from the other program's company \"Godavari Drip & Pump Works\": 6 events committed.")
            .press(&[(Key::R, Modifiers::ALT)])
            .wait(60)
            .expect_in("Import from another app", "Import from another app", "Check against the other program: Godavari Drip & Pump Works"),
        shot("import.checked-clean", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_import_server_port())
            .click_named("Company in the other app")
            .type_text("Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .expect_in("Import from another app", "Import from another app", "Imported from the other program's company \"Godavari Drip & Pump Works\": 6 events committed.")
            .press(&[(Key::R, Modifiers::ALT)])
            .wait(60)
            .expect_in("Import from another app", "Import from another app", "Check against the other program: Godavari Drip & Pump Works"),
        shot("import.check-failed", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Company in the other app")
            .type_text("Godavari Drip & Pump Works")
            .press(&[(Key::R, Modifiers::ALT)])
            .wait(60)
            .expect_in("Import from another app", "Import from another app", "Error: could not check \"Godavari Drip & Pump Works\" against the other app at localhost:9000: The other program is not running or not accepting connections on port 9000"),
        // S23: Ctrl+P on the check shown: the print preview of every line with both figures.
        shot("import.print-preview", &[palette])
            .query("Import from another app")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Blank)
            .click_named("Host")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("127.0.0.1")
            .click_named("Port")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text(fake_differing_server_port())
            .click_named("Company in the other app")
            .type_text("Godavari Drip & Pump Works")
            .press(&[(Key::Enter, NONE)])
            .expect_in("Import from another app", "Import from another app", "Imported from the other program's company \"Godavari Drip & Pump Works\": 6 events committed.")
            .press(&[(Key::R, Modifiers::ALT)])
            .wait(60)
            .expect_in("Import from another app", "Import from another app", "Check against the other program: Godavari Drip & Pump Works")
            .press(&[(Key::P, Modifiers::COMMAND)])
            .wait(60)
            .expect_bar("Import from another app", "Print preview"),
        // S22: Alt+O on the sample company opens the import screen at the import from a file.
        // Right from Create is the Import card (never Down, which reaches Open).
        shot(
            "import.no-company",
            &[(Key::ArrowRight, NONE), (Key::Enter, NONE)],
        )
        .on(Fixture::Cold)
        .expect_in(
            "Import from another app",
            "Import from another app",
            "No company is open yet.",
        ),
        shot("start.recent", &[])
            .on(Fixture::ColdRecent)
            .expect("Start", Some("Godavari Drip & Pump Works")),
        // Round s31: file jobs are held, then Enter opens the sample company from the list: its
        // file is read on another thread, but the answer waits, so the Start screen stays on the
        // opening state (the status, Home's shape, skeleton chips; UX review F-28).
        shot("start.opening", &[])
            .on(Fixture::ColdRecent)
            .hold_files()
            .press(&[(Key::Enter, NONE)])
            .wait(30),
        // S23: users and security. The administrator's users and levels, then the same screen
        // before security control is on, then its encrypt view.
        shot("security.users", &[palette])
            .query("Users and security")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariSecured)
            .wait(4)
            .expect("Users and security", None),
        shot("security.off", &[palette])
            .query("Users and security")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Godavari)
            .wait(4)
            .expect("Users and security", None),
        shot("security.encrypt", &[palette])
            .query("Users and security")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::Godavari)
            .wait(4)
            .press(&[(Key::E, Modifiers::ALT)])
            .expect("Users and security", None),
        shot("security.recovery-key", &[])
            .on(Fixture::Godavari)
            .push_screen(recovery_key_screen)
            .expect("Users and security", None),
        shot("home.auditor", &[])
            .on(Fixture::GodavariAuditor)
            .expect("Home", None),
        // F3 from Home: the data folder and the recent list, A to Z, with the open company
        // marked and the next one selected.
        shot("start.switch", &[(Key::F3, NONE)])
            .on(Fixture::GodavariRecent)
            .expect("Switch company", Some("Kaveri Valley Traders")),
        // Export to XML: the folder typed as the mock shows it, under the capture's home folder
        // (never the machine's: the repository is public), then the done card.
        shot("ca.export", &[palette])
            .query("Export to XML")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariRecent)
            .click_named("Folder")
            .press(&[(Key::A, Modifiers::COMMAND)])
            .type_text("~/Documents/Ledgerly/Exports")
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("Export to XML", None),
        shot("ca.sheet-import", &[])
            .on(Fixture::GodavariTemplate)
            .push_screen(sheet_import_screen)
            .wait(6)
            .press(&[(Key::P, Modifiers::ALT)])
            .wait(20)
            .expect("Import from a spreadsheet", None),
        // Round s32: Alt+S sets Save for to All companies and Ctrl+S saves "Monthly payments"
        // in the settings folder, which every company lists.
        shot("ca.sheet-all-companies", &[])
            .on(Fixture::GodavariTemplateShared)
            .push_screen(sheet_all_companies_screen)
            .wait(6)
            .press(&[(Key::P, Modifiers::ALT)])
            .wait(20)
            .press(&[(Key::S, Modifiers::ALT)])
            .press(&[(Key::S, Modifiers::COMMAND)])
            .wait(20)
            .expect("Import from a spreadsheet", None),
        // The Items worksheet of a workbook as stock items, previewed.
        shot("ca.sheet-stock-items", &[])
            .on(Fixture::GodavariStock)
            .push_screen(stock_sheet_screen)
            .wait(6)
            .press(&[(Key::P, Modifiers::ALT)])
            .wait(20)
            .expect("Import from a spreadsheet", None),
        // Alt+D on the saved template "Bank payments" asks first.
        shot("ca.sheet-delete-template", &[])
            .on(Fixture::GodavariTemplate)
            .push_screen(sheet_import_screen)
            .wait(6)
            .press(&[(Key::P, Modifiers::ALT)])
            .wait(20)
            .press(&[(Key::D, Modifiers::ALT)])
            .expect_bar("Import from a spreadsheet", "Delete template?"),
        // The forms of Users and security, each opened by its key.
        shot("security.user-new", &[palette])
            .query("Users and security")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariSecured)
            .wait(4)
            .press(&[(Key::C, Modifiers::ALT)])
            .click_named("User name")
            .type_text("Anil")
            .expect_bar("Users and security", "Create user"),
        shot("security.user-alter", &[palette])
            .query("Users and security")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariSecured)
            .wait(4)
            .seek("Ravi")
            .press(&[(Key::Enter, NONE)])
            .expect_bar("Users and security", "Alter user"),
        shot("security.change-password", &[palette])
            .query("Users and security")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariRavi)
            .wait(4)
            .press(&[(Key::W, Modifiers::ALT)])
            .expect_bar("Users and security", "Change password"),
        shot("security.level", &[])
            .on(Fixture::GodavariLevel)
            .push_screen(level_screen)
            .wait(6)
            .expect_bar("Users and security", "Security level"),
        shot("security.off-confirm", &[palette])
            .query("Users and security")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariSecured)
            .wait(4)
            .press(&[(Key::X, Modifiers::ALT)])
            .expect_bar("Users and security", "Switch security control off"),
        shot("security.encrypted", &[palette])
            .query("Users and security")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariEncrypted)
            .wait(4)
            .expect("Users and security", None),
        shot("security.vault-password", &[palette])
            .query("Users and security")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariEncrypted)
            .wait(4)
            .press(&[(Key::V, Modifiers::ALT)])
            .expect_bar("Users and security", "Vault password"),
        // The gate on opening an encrypted, secured company from the recent list.
        shot("security.unlock", &[(Key::Enter, NONE)])
            .on(Fixture::ColdLocked)
            .wait(4)
            .expect("Unlock company", None),
        shot("security.unlock-wrong", &[(Key::Enter, NONE)])
            .on(Fixture::ColdLocked)
            .wait(4)
            .click_named("Vault password")
            .type_text("wrongpw!")
            .press(&[(Key::Enter, NONE)])
            .wait(40)
            .expect("Unlock company", None),
        shot("security.recover", &[(Key::Enter, NONE)])
            .on(Fixture::ColdLocked)
            .wait(4)
            .press(&[(Key::R, Modifiers::ALT)])
            .expect("Unlock company", None),
        shot("security.sign-in", &[(Key::Enter, NONE)])
            .on(Fixture::ColdLocked)
            .wait(4)
            .click_named("Vault password")
            .type_text("vault-pass")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect("Sign in", None),
        shot("security.sign-in-wrong", &[(Key::Enter, NONE)])
            .on(Fixture::ColdLocked)
            .wait(4)
            .click_named("Vault password")
            .type_text("vault-pass")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .click_named("User name")
            .type_text("Ravi")
            .click_named("Password")
            .type_text("nopass")
            .press(&[(Key::Enter, NONE)])
            .wait(40)
            .expect("Sign in", None),
        shot("home.new-tab", &[new_tab]).expect("Home", None),
        // Ctrl+T and Ctrl+\ before any company is open.
        shot("setup.new-tab", &[new_tab]).on(Fixture::Cold),
        shot("setup.rail", &[(Key::Backslash, Modifiers::COMMAND)]).on(Fixture::Cold),
        shot("home.gst-unsupported", &[]).on(Fixture::GodavariNo2b),
        // The worker is held, so each report's request never answers: the computing card.
        shot("trial-balance.loading", &[palette])
            .query("Trial Balance")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariHeld)
            .expect_bar("Trial balance", "Computing"),
        shot("profit-and-loss.loading", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariHeld)
            .expect_bar("Profit and loss", "Computing"),
        shot("outstanding.loading", &[palette])
            .query("Bills receivable")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariHeld)
            .expect_bar("Bills receivable", "Computing"),
        shot("stock-summary.loading", &[palette])
            .query("Stock Summary")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariHeld)
            .expect_bar("Stock summary", "Computing"),
        shot("profit-and-loss.detailed", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss")
            .press(&[(Key::F1, Modifiers::ALT)])
            .expect_bar("Profit and loss", "Profit and loss"),
        // Ctrl+P opens the preview of the engine's pages; Ctrl+P there saves, so the saved and
        // failed states are two presses, with the preview's key bar between them.
        shot("profit-and-loss.print-preview", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss")
            .press(&[(Key::P, Modifiers::COMMAND)])
            .expect_bar("Profit and loss", "Print preview")
            .wait(20),
        // Round s49: P in the preview sends the pages to the default printer (the capture's
        // stand-in print service answers with request 12).
        shot("profit-and-loss.print-sent", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss")
            .press(&[(Key::P, Modifiers::COMMAND)])
            .expect_bar("Profit and loss", "Print preview")
            .wait(20)
            .press(&[(Key::P, NONE)])
            .wait(60)
            .expect_bar("Profit and loss", "Profit and loss"),
        // The worker is held once the report is up, so the PDF stays "preparing".
        shot("profit-and-loss.print-busy", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss")
            .hold_worker()
            .press(&[(Key::P, Modifiers::COMMAND)])
            .wait(30)
            .expect_bar("Profit and loss", "Profit and loss"),
        shot("profit-and-loss.print-saved", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss")
            .press(&[(Key::P, Modifiers::COMMAND)])
            .expect_bar("Profit and loss", "Print preview")
            .script_save(SaveTarget::Writable)
            .press(&[(Key::P, Modifiers::COMMAND)])
            .wait(120)
            .expect_bar("Profit and loss", "Profit and loss"),
        shot("profit-and-loss.print-failed", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss")
            .press(&[(Key::P, Modifiers::COMMAND)])
            .expect_bar("Profit and loss", "Print preview")
            .script_save(SaveTarget::MissingFolder)
            .press(&[(Key::P, Modifiers::COMMAND)])
            .wait(120)
            .expect_bar("Profit and loss", "Profit and loss"),
        // The settings in the preview's card: A5, 2 copies, page 1 only (the mock's
        // `profit-and-loss.print-config`), then a range past the last page.
        shot("profit-and-loss.print-config", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss")
            .press(&[(Key::P, Modifiers::COMMAND)])
            .expect_bar("Profit and loss", "Print preview")
            .click_named("A5")
            .click_named("Copies")
            .press(&[SELECT_ALL])
            .type_text("2")
            .click_named("Pages to print")
            .type_text("1")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_bar("Profit and loss", "Print preview"),
        shot("profit-and-loss.print-range-error", &[palette])
            .query("Profit and Loss")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Profit and loss", "Profit and loss")
            .press(&[(Key::P, Modifiers::COMMAND)])
            .expect_bar("Profit and loss", "Print preview")
            .click_named("Pages to print")
            .type_text("5-6")
            .press(&[(Key::Enter, NONE)])
            .wait(60)
            .expect_bar("Profit and loss", "Print preview"),
        // The invoice, the day book and a journal printed through the page renderer.
        // SI/0412, two items with two HSN codes: the tax summary has one row for each code.
        shot(
            "sales-invoice.print-preview",
            &[(Key::D, NONE), (Key::F2, Modifiers::ALT)],
        )
        .then(&[SELECT_ALL])
        .type_text("01-11-2026")
        .press(&[(Key::Tab, NONE), SELECT_ALL])
        .type_text("20-11-2026")
        .press(&[(Key::Enter, NONE)])
        .seek_by(Key::K, NONE, "Shree Ganesh Traders")
        .press(&[(Key::Enter, Modifiers::COMMAND)])
        .expect("SI/0412", None)
        .press(&[(Key::P, Modifiers::COMMAND)])
        .wait(60)
        .expect_bar("Sales invoice", "Print preview"),
        shot("day-book.print-preview", &[(Key::D, NONE)])
            .expect("Day book", None)
            .press(&[(Key::P, Modifiers::COMMAND)])
            .wait(60)
            .expect_bar("Day book", "Print preview"),
        shot("journal.print-preview", &[(Key::D, NONE)])
            .expect("Day book", None)
            .seek("Depreciation")
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .expect("JV/0032", None)
            .press(&[(Key::P, Modifiers::COMMAND)])
            .wait(60)
            .expect_bar("Journal", "Print preview"),
        // The worker is held: the GST returns have not been asked for yet.
        shot("gst.gstr1-not-loaded", &[(Key::G, NONE), (Key::Num1, NONE)])
            .on(Fixture::GodavariHeld)
            .expect("GST returns", None),
        shot(
            "gst.gstr3b-not-loaded",
            &[(Key::G, NONE), (Key::Num2, NONE)],
        )
        .on(Fixture::GodavariHeld)
        .expect("GST returns", None),
        // October's GSTR-3B: the engine refuses it, because a ledger line has no GST
        // classification (a real refusal of the sample's books).
        shot(
            "gst.gstr3b-unsupported",
            &[(Key::G, NONE), (Key::Num2, NONE)],
        )
        .expect("GST returns", None)
        .press(&[(Key::F2, Modifiers::ALT), (Key::K, NONE)])
        .expect("GST returns", Some("October 2026"))
        .press(&[(Key::Enter, NONE)])
        .wait(90)
        .expect("GST returns", None),
        // The mock's state is the Edit log tab waiting for the log (round s32): the screen opens
        // on Integrity certificate from the palette, then the Edit log tab is clicked, and its read
        // waits behind the held worker.
        shot("audit.loading", &[palette])
            .query("Integrity Certificate")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariHeld)
            .expect("Audit", None)
            .click_named("Edit log")
            .expect("Audit", None),
        shot("audit.unsupported", &[palette])
            .query("Integrity Certificate")
            .then(&[(Key::Enter, NONE)])
            .expect_bar("Audit", "Audit")
            .click_named("Edits after lock")
            .wait(60)
            .expect_bar("Audit", "Audit"),
        shot("masters.loading", &[(Key::M, NONE)]).on(Fixture::GodavariHeld),
        // s28 skeletons. The TDS screen's request waits behind the hold.
        shot("tds.loading", &[palette])
            .on(Fixture::Tds)
            .query("TDS and TCS")
            .then(&[])
            .hold_worker()
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect("TDS and TCS", None),
        // The backup settings and list wait behind the hold.
        shot("backup.loading", &[palette])
            .query("Backups and updates")
            .then(&[(Key::Enter, NONE)])
            .on(Fixture::GodavariHeld)
            .wait(30)
            .expect("Backups and updates", None),
        // Reduce motion from the palette (the capture shell keeps no config folder, so nothing
        // is written), then the Updates tab shows it on.
        shot("backup.updates-reduced-motion", &[palette])
            .query("Reduce motion")
            .then(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[palette])
            .type_text("Backups and updates")
            .wait(10)
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .press(&[(Key::Num2, NONE)])
            .wait(300)
            .expect("Backups and updates", None),
        // The sales invoice is opened, then its masters are taken away and asked for again
        // behind the hold: the form waits for them.
        shot("sales-invoice.loading", &[(Key::F8, NONE)])
            .wait(30)
            .hold_worker()
            .drop_books()
            .wait(30),
        // The voucher opens with the hold on, so its audit log is not read yet.
        debtors_ledger("balance-sheet.voucher-audit-loading")
            .seek(DEBTORS_VOUCHER_ROW)
            .hold_worker()
            .press(&[(Key::Enter, Modifiers::COMMAND)])
            .wait(30)
            .expect("SI/0412", None),
        // The tier is read behind the hold: the gate's skeleton where its note will be.
        shot("ask.gate-reading", &[palette])
            .query("Ask your books")
            .then(&[])
            .hold_worker()
            .press(&[(Key::Enter, NONE)])
            .wait(30)
            .expect_bar("Ask your books", "Ask your books")
            .on(Fixture::GodavariWords)
            .ai_on(),
        shot("masters.no-match", &[(Key::M, NONE)]).type_text("zzqx"),
        shot("masters.empty", &[(Key::M, NONE)])
            .on(Fixture::Blank)
            .expect("Masters", Some("Ledgers")),
        shot("masters.items-empty", &[(Key::M, NONE)])
            .on(Fixture::BlankInventory)
            .seek_by(Key::ArrowRight, Modifiers::ALT, "Stock items")
            .expect("Masters", Some("Stock items")),
        shot("masters.create-item", &[(Key::M, NONE)])
            .seek_by(Key::ArrowRight, Modifiers::ALT, "Brass nozzle set (6 pc)")
            .press(&[(Key::C, Modifiers::ALT)])
            .expect_bar("Masters", "Stock item"),
        // Round s25: Track batches on asks whether to track the date of manufacturing and to use
        // expiry dates; the first is switched on, as the mock draws it.
        shot("masters.create-item-batches", &[(Key::M, NONE)])
            .seek_by(Key::ArrowRight, Modifiers::ALT, "Brass nozzle set (6 pc)")
            .press(&[(Key::C, Modifiers::ALT)])
            .click_named("Track batches")
            .click_named("Track date of manufacturing")
            .expect_bar("Masters", "Stock item"),
    ]
}

/// Ctrl+A: in a text field, selects all of its text.
const SELECT_ALL: (Key, Modifiers) = (Key::A, Modifiers::COMMAND);

/// Where the snapshot run is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Waiting for the books and the first figures.
    Warm,
    /// A fresh shell is checked for a clean Home before the shot's keys go in.
    Home,
    /// Keys of the current shot go in on the next frame.
    Keys,
    /// The palette query goes in.
    Query,
    /// The keys after the query go in.
    After,
    /// Letting the screen load from the worker.
    Settle,
    /// A screenshot was asked for.
    Capture,
    /// All shots saved.
    Done,
}

struct Snapshots {
    /// The hold on the worker of a [`Fixture::GodavariHeld`] shot. Declared first so that it is
    /// dropped before the shell it belongs to, or the worker thread would never end.
    held: Option<Hold>,
    /// The hold on file jobs of a `start.opening` shot, released before the next shot opens.
    files_held: Option<ledgerly_app::shell::FileJobsHold>,
    shell: Shell,
    out: PathBuf,
    shots: Vec<Shot>,
    index: usize,
    stage: Stage,
    frames: u32,
    /// Keys still to press, one per frame with a gap, so the screen reacts to each before the next.
    inject: VecDeque<Inject>,
    /// Frames to wait before the next queued key.
    gap: u32,
    image: Arc<Mutex<Option<Arc<egui::ColorImage>>>>,
    /// The company file open in the shell.
    company: Fixture,
    /// Frames the front `Seek` or `Expect` has waited so far.
    reach_frames: u32,
    /// J presses the front `Seek` has made so far.
    seek_presses: u32,
    /// The named widgets of the last frame, for [`Inject::ClickNamed`].
    named: Vec<ledgerly_app::ui::capture::NamedRect>,
    /// Where the wheel turns for the front `ClickNamedScrolling`, once its anchor row was found.
    scroll_at: Option<egui::Pos2>,
    /// True while the modifiers of an injected key are still reported as held.
    modifiers_held: bool,
    /// Each capture whose painted text named a local folder (`/media/`, `/home/`), with that
    /// text. The run fails at its end when there is one, so no committed image shows a local path.
    local_paths: Vec<(String, String)>,
}

impl Snapshots {
    /// One step of a `Seek`: done when the cursor is on `label`, otherwise one J press (after
    /// the screen had time to load its rows).
    fn seek_step(
        &mut self,
        label: &'static str,
        key: Key,
        modifiers: Modifiers,
        raw_input: &mut egui::RawInput,
    ) {
        let state = self.shots[self.index].label();
        let cursor = self.shell.top_cursor_label();
        if cursor.as_deref() == Some(label) {
            self.inject.pop_front();
            self.reach_frames = 0;
            self.seek_presses = 0;
            self.gap = 6;
            return;
        }
        self.reach_frames += 1;
        if cursor.is_none() && self.reach_frames < 30 {
            return;
        }
        assert!(
            self.seek_presses < SEEK_PRESSES_MAX,
            "{state}: the cursor never reached the row {label:?} on the screen {:?} (cursor now \
             {cursor:?}, {} J presses)",
            self.shell
                .tabs()
                .active_stack()
                .map(|stack| stack.top_title(&ledgerly_app::i18n::Tr::default())),
            self.seek_presses,
        );
        for pressed in [true, false] {
            raw_input.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
        self.seek_presses += 1;
        self.gap = 6;
    }

    /// One step of an `Expect`: done when the top screen is the expected one, a panic when it is
    /// not after the screen had time to load.
    fn expect_step(&mut self, expect: Expect) {
        let title = self
            .shell
            .tabs()
            .active_stack()
            .map_or_default(|stack| stack.top_title(&ledgerly_app::i18n::Tr::default()));
        let key_bar = self.shell.top_key_bar_name();
        let cursor = self.shell.top_cursor_label();
        let reached = (title == expect.title
            || s112::in_words_shown(expect.title).contains(&title))
            && expect
                .key_bar
                .is_none_or(|k| key_bar == k || key_bar == ledgerly_app::i18n::lit(k))
            && expect.cursor.is_none_or(|c| cursor.as_deref() == Some(c));
        if reached {
            self.inject.pop_front();
            self.reach_frames = 0;
            return;
        }
        self.reach_frames += 1;
        assert!(
            self.reach_frames < REACH_FRAMES_MAX,
            "{}: expected the screen {:?} (key bar {:?}, cursor {:?}) but the capture would show \
             {title:?} (key bar {key_bar:?}, cursor {cursor:?})",
            self.shots[self.index].label(),
            expect.title,
            expect.key_bar,
            expect.cursor,
        );
    }

    /// One step of a `ClickNamed`: the click once exactly one widget has the name, otherwise a
    /// wait for the screen to draw it.
    fn click_named_step(
        &mut self,
        name: &'static str,
        scroll_over: Option<&'static str>,
        at_start: bool,
        raw_input: &mut egui::RawInput,
    ) {
        self.click_named_in_step(None, name, scroll_over, at_start, raw_input);
    }

    /// As `click_named_step`, for the widget `name` inside the list `list` when one is given
    /// ([`ledgerly_app::ui::capture::find_named_in`]).
    fn click_named_in_step(
        &mut self,
        list: Option<&'static str>,
        name: &'static str,
        scroll_over: Option<&'static str>,
        at_start: bool,
        raw_input: &mut egui::RawInput,
    ) {
        let found = match list {
            Some(list) => ledgerly_app::ui::capture::find_named_in(&self.named, list, name),
            None if at_start => ledgerly_app::ui::capture::find_named_start(&self.named, name),
            None => s112::in_words_shown(name)
                .iter()
                .find_map(|shown| ledgerly_app::ui::capture::find_named(&self.named, shown).ok())
                .map_or_else(
                    || ledgerly_app::ui::capture::find_named(&self.named, name),
                    Ok,
                ),
        };
        match found {
            Ok(pos) => {
                self.inject.pop_front();
                self.reach_frames = 0;
                self.scroll_at = None;
                self.gap = 6;
                push_click(raw_input, pos);
            }
            Err(e) => {
                self.reach_frames += 1;
                assert!(
                    self.reach_frames < REACH_FRAMES_MAX,
                    "{}: {e}",
                    self.shots[self.index].label(),
                );
                // A row of a list that has not scrolled to it yet: one notch, then a pause for
                // the scroll to settle.
                if let Some(over) = scroll_over
                    && let Some(pos) = self.scroll_at.or_else(|| {
                        // The anchor in the words of the shot's language, else as it is.
                        let named = &self.named;
                        let find = |name: &str| ledgerly_app::ui::capture::find_named(named, name);
                        s112::in_words_shown(over)
                            .iter()
                            .find_map(|shown| find(shown).ok())
                            .or_else(|| find(over).ok())
                    })
                {
                    // The wheel stays where the anchor row was found, over the list, after
                    // that row has itself scrolled out of view.
                    self.scroll_at = Some(pos);
                    raw_input.events.push(Event::PointerMoved(pos));
                    raw_input.events.push(Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0.0, SCROLL_NOTCH),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: Modifiers::NONE,
                    });
                    self.gap = NOTCH_SETTLE_FRAMES;
                }
            }
        }
    }

    /// One step of a `ScrollUntilShown`: done once `count` widgets are named `name`, else one
    /// notch down over the widget `over` (where it was first found), then a pause to settle.
    fn scroll_until_step(
        &mut self,
        name: &'static str,
        count: usize,
        over: &'static str,
        raw_input: &mut egui::RawInput,
    ) {
        if self.named.iter().filter(|r| r.name == name).count() >= count {
            self.inject.pop_front();
            self.reach_frames = 0;
            self.scroll_at = None;
            self.gap = 6;
            return;
        }
        self.reach_frames += 1;
        assert!(
            self.reach_frames < REACH_FRAMES_MAX,
            "{}: fewer than {count} widgets named {name:?}",
            self.shots[self.index].label(),
        );
        if let Some(pos) = self
            .scroll_at
            .or_else(|| ledgerly_app::ui::capture::find_named(&self.named, over).ok())
        {
            self.scroll_at = Some(pos);
            raw_input.events.push(Event::PointerMoved(pos));
            raw_input.events.push(Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, SCROLL_NOTCH),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            });
            self.gap = NOTCH_SETTLE_FRAMES;
        }
    }

    /// One step of a `WheelToTop`: once the widget `over` is on screen, one turn of the wheel up
    /// over it, far enough for any form here, then a pause for the scroll to settle.
    fn wheel_step(&mut self, over: &'static str, raw_input: &mut egui::RawInput) {
        match ledgerly_app::ui::capture::find_named(&self.named, over) {
            Ok(pos) => {
                self.inject.pop_front();
                self.reach_frames = 0;
                raw_input.events.push(Event::PointerMoved(pos));
                raw_input.events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, WHEEL_TO_TOP),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: Modifiers::NONE,
                });
                self.gap = NOTCH_SETTLE_FRAMES;
            }
            Err(e) => {
                self.reach_frames += 1;
                assert!(
                    self.reach_frames < REACH_FRAMES_MAX,
                    "{}: {e}",
                    self.shots[self.index].label(),
                );
            }
        }
    }

    /// Closes the open company and opens `company` on a new shell, as the start of the run does.
    fn reopen(&mut self, ctx: &egui::Context, company: Fixture) -> Stage {
        // Scroll offsets, open popups, collapsing headers and the focus live in the egui context,
        // not in the shell, so they are cleared too.
        ctx.memory_mut(|m| {
            m.data.clear();
            m.reset_areas();
            m.stop_text_input();
        });
        // The clear took the skeletons' resting phase with it.
        ledgerly_app::ui::skeleton::set_motion(
            ctx,
            ledgerly_app::ui::skeleton::Motion::Fixed(ledgerly_app::ui::skeleton::SETTLED_PHASE),
        );
        // The hold goes first: the old shell's worker thread ends only once it is released.
        self.held = None;
        self.files_held = None;
        let (shell, stage, held) = company.shell(&self.out);
        self.shell = shell;
        self.held = held;
        self.company = company;
        // The setup wizard never overwrites a company file; a shot that created one leaves none.
        let _removed = std::fs::remove_file(SETUP_FILE);
        stage
    }

    fn next_stage(&mut self, stage: Stage) {
        self.stage = stage;
        self.frames = 0;
    }

    /// True when the shell shows a clean Home: the active tab's stack at its root, the palette
    /// closed, Home's comparison and rule dialogs closed and no toast on screen.
    fn clean_home(&self) -> bool {
        !self.shell.palette().is_open()
            && self.shell.notice().is_none()
            && self.shell.tabs().active_stack().is_some_and(|stack| {
                let title = stack.top_title(&ledgerly_app::i18n::Tr::default());
                stack.depth() == 1 && title != HOME_COMPARE_TITLE && title != HOME_RULE_TITLE
            })
    }

    fn write_shot(&self, image: &egui::ColorImage) {
        let current = &self.shots[self.index];
        let dir = self.out.join(current.theme.dir());
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{}.ppm", current.state));
        let [w, h] = image.size;
        let mut file = std::fs::File::create(&path).unwrap();
        write!(file, "P6\n{w} {h}\n255\n").unwrap();
        let mut bytes = Vec::with_capacity(w * h * 3);
        for px in &image.pixels {
            bytes.extend_from_slice(&[px.r(), px.g(), px.b()]);
        }
        file.write_all(&bytes).unwrap();
        println!("saved {}", path.display());
    }
}

/// A primary click at `pos`.
fn push_click(raw_input: &mut egui::RawInput, pos: egui::Pos2) {
    // The capture window has no window manager, so it is never given the keyboard; egui reports
    // no widget as focused then, and a click could not move the keyboard. A click on a window is
    // what gives it the keyboard.
    raw_input.focused = true;
    raw_input.events.push(Event::PointerMoved(pos));
    for pressed in [true, false] {
        raw_input.events.push(Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
}

impl eframe::App for Snapshots {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // A window under a server with no window manager may not get the keyboard, and a field of
        // an unfocused window draws as if it did not have it.
        raw_input.focused = true;
        // No hover from the real pointer or an earlier click may reach a capture.
        ledgerly_app::ui::capture::park_pointer(raw_input);
        if self.modifiers_held {
            // The modifiers of the last injected key are let go a frame after it.
            raw_input
                .events
                .push(Event::ModifiersChanged(Modifiers::NONE));
            self.modifiers_held = false;
        }
        if self.gap > 0 {
            self.gap -= 1;
            return;
        }
        match self.inject.front().copied() {
            Some(Inject::Seek(label)) => {
                self.seek_step(label, Key::J, Modifiers::NONE, raw_input);
                return;
            }
            Some(Inject::SeekBy(key, modifiers, label)) => {
                self.seek_step(label, key, modifiers, raw_input);
                return;
            }
            Some(Inject::Expect(expect)) => {
                self.expect_step(expect);
                return;
            }
            Some(Inject::ClickNamed(name)) => {
                self.click_named_step(name, None, false, raw_input);
                return;
            }
            Some(Inject::ClickNamedScrolling(name, visible)) => {
                self.click_named_step(name, Some(visible), false, raw_input);
                return;
            }
            Some(Inject::ClickNamedInScrolling(list, name, visible)) => {
                self.click_named_in_step(Some(list), name, Some(visible), false, raw_input);
                return;
            }
            Some(Inject::ClickNamedStart(name)) => {
                self.click_named_step(name, None, true, raw_input);
                return;
            }
            Some(Inject::ScrollUntilShown(name, count, over)) => {
                self.scroll_until_step(name, count, over, raw_input);
                return;
            }
            Some(Inject::WheelToTop(over)) => {
                self.wheel_step(over, raw_input);
                return;
            }
            Some(_) | None => {}
        }
        if let Some(item) = self.inject.pop_front() {
            // A wheel scroll is animated over several frames; the next click waits for it to end.
            self.gap = match item {
                Inject::Wait(frames) => frames,
                Inject::Seek(_)
                | Inject::SeekBy(..)
                | Inject::Expect(_)
                | Inject::ClickNamed(_)
                | Inject::ClickNamedStart(_)
                | Inject::ClickNamedScrolling(..)
                | Inject::ClickNamedInScrolling(..)
                | Inject::ScrollUntilShown(..)
                | Inject::WheelToTop(_) => 0,
                Inject::HoldWorker
                | Inject::HoldFiles
                | Inject::DropBooks
                | Inject::OpenUnnamed
                | Inject::App(_)
                | Inject::PushScreen(_)
                | Inject::Key(..)
                | Inject::Text(_)
                | Inject::ScriptFile(_)
                | Inject::ScriptSave(_) => 6,
            };
            match item {
                Inject::Key(key, modifiers) => {
                    // A real keyboard reports the held modifiers as state too, and some screens
                    // read that state (Shift+Enter is "back" by `modifiers.shift`).
                    if modifiers != Modifiers::NONE {
                        raw_input.events.push(Event::ModifiersChanged(modifiers));
                        self.modifiers_held = true;
                    }
                    for pressed in [true, false] {
                        raw_input.events.push(Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers,
                        });
                    }
                }
                Inject::Text(text) => raw_input.events.push(Event::Text(text.to_owned())),
                Inject::Wait(_)
                | Inject::Seek(_)
                | Inject::SeekBy(..)
                | Inject::Expect(_)
                | Inject::ClickNamed(_)
                | Inject::ClickNamedStart(_)
                | Inject::ClickNamedScrolling(..)
                | Inject::ClickNamedInScrolling(..)
                | Inject::ScrollUntilShown(..)
                | Inject::WheelToTop(_) => {}
                Inject::App(change) => change(self.shell.app_ctx_mut()),
                Inject::PushScreen(build) => push(&mut self.shell, build(&self.out)),
                Inject::HoldWorker => {
                    self.held = self.shell.app_ctx_mut().api.as_ref().map(ApiWorker::hold);
                }
                Inject::HoldFiles => {
                    self.files_held = Some(ledgerly_app::shell::hold_file_jobs());
                }
                Inject::DropBooks => {
                    let app = self.shell.app_ctx_mut();
                    app.opening = app.books.take().map(|books| ledgerly_app::Opening::Named {
                        name: books.company.name.clone(),
                        year: ledgerly_core::FinancialYear {
                            start: books.company.fy_start,
                        }
                        .label(),
                    });
                }
                Inject::OpenUnnamed => {
                    let app = self.shell.app_ctx_mut();
                    app.books = None;
                    app.lock_date = None;
                    app.ai_tier = None;
                    app.opening = Some(ledgerly_app::Opening::Unnamed);
                }
                Inject::ScriptFile(file) => {
                    ledgerly_app::ui::dialogs::script_open_file(file.write(&self.out));
                }
                Inject::ScriptSave(target) => {
                    ledgerly_app::ui::dialogs::script_save_file(target.path(&self.out));
                }
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shell.show(ui);
        self.named = ledgerly_app::ui::capture::collect_named(ui.ctx());
        ui.ctx().request_repaint();
        self.frames += 1;
        match self.stage {
            Stage::Warm => {
                if self.shell.app_ctx_mut().books.is_some() && self.frames > 90 {
                    self.next_stage(Stage::Home);
                }
            }
            Stage::Home => {
                if self.clean_home() {
                    self.next_stage(Stage::Keys);
                } else {
                    assert!(
                        self.frames < HOME_FRAMES_MAX,
                        "a fresh shell did not show a clean Home before {}: stack depth {:?}, \
                         palette open: {}, notice: {:?}",
                        self.shots[self.index].label(),
                        self.shell.tabs().active_stack().map(ScreenStack::depth),
                        self.shell.palette().is_open(),
                        self.shell.notice(),
                    );
                }
            }
            Stage::Keys => {
                let current = &self.shots[self.index];
                self.shell.set_theme(current.theme.kind());
                self.shell.set_language(current.lang);
                ledgerly_app::release::set_ai_enabled(current.ai);
                self.inject = current
                    .keys
                    .iter()
                    .map(|(k, m)| Inject::Key(*k, *m))
                    .collect();
                self.next_stage(Stage::Query);
            }
            Stage::Query => {
                if self.inject.is_empty() && self.gap == 0 && self.frames > 5 {
                    if let Some(query) = self.shots[self.index].query {
                        self.shell.palette_mut().set_query(query);
                    }
                    self.next_stage(Stage::After);
                }
            }
            Stage::After => {
                if self.frames > 5 {
                    self.inject = self.shots[self.index].after.iter().copied().collect();
                    self.next_stage(Stage::Settle);
                }
            }
            Stage::Settle => {
                // The wizard's Finish creates a company file on a background thread, and the screen
                // moves to Done only when that finishes, so the Done shot waits longer. The other
                // setup steps draw at once and settle like any shot.
                let state = self.shots[self.index].state;
                let state = state.strip_prefix(SMALL).unwrap_or(state);
                let state = state.strip_prefix(WIDE).unwrap_or(state);
                let settle = if state == "setup.done" {
                    SETUP_SETTLE_FRAMES
                } else if state == "sales-invoice.saved" {
                    SAVE_SETTLE_FRAMES
                } else if state.starts_with("sales-invoice.")
                    || state.starts_with("payment.")
                    || state.starts_with("receipt.")
                    || ENGINE_SETTLED.iter().any(|p| state.starts_with(p))
                {
                    // The engine answers tax, the voucher number and the balance one after the
                    // other, each only once the one before it has settled.
                    240
                } else {
                    60
                };
                if self.inject.is_empty() && self.gap == 0 && self.frames > settle {
                    let painted = ledgerly_app::ui::capture::painted_text(ui.ctx());
                    if let Some(text) = ledgerly_app::ui::shown_path::first_local_path(
                        painted.iter().map(String::as_str),
                    ) {
                        self.local_paths
                            .push((self.shots[self.index].label(), text.to_owned()));
                    }
                    let slot = Arc::clone(&self.image);
                    ui.ctx().request_screenshot(move |image| {
                        if let Ok(mut held) = slot.lock() {
                            *held = Some(image);
                        }
                    });
                    self.next_stage(Stage::Capture);
                }
            }
            Stage::Capture => {
                let taken = self.image.lock().ok().and_then(|mut held| held.take());
                if let Some(image) = taken {
                    self.write_shot(&image);
                    // Restore the default theme; the next entry sets its own.
                    self.shell.set_theme(ThemeKind::Light);
                    self.shell.set_language("en");
                    // And the skeletons' resting band: a shot may have turned Reduce motion on.
                    ledgerly_app::ui::skeleton::set_motion(
                        ui.ctx(),
                        ledgerly_app::ui::skeleton::Motion::Fixed(
                            ledgerly_app::ui::skeleton::SETTLED_PHASE,
                        ),
                    );
                    self.index += 1;
                    if self.index == self.shots.len() {
                        assert!(
                            self.local_paths.is_empty(),
                            "these captures show a local folder; name it with \
                             ui::shown_path::shown_path: {:#?}",
                            self.local_paths
                        );
                        self.next_stage(Stage::Done);
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    } else {
                        // The next shot starts on a fresh shell and company file.
                        let wanted = self.shots[self.index].company;
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::InnerSize(
                            window_size(self.shots[self.index].state).into(),
                        ));
                        let stage = self.reopen(ui.ctx(), wanted);
                        self.next_stage(stage);
                    }
                } else {
                    assert!(self.frames < 600, "no screenshot arrived");
                }
            }
            Stage::Done => {}
        }
    }
}

/// The output directory and the optional `--only` substring, from the command line.
fn parse_args() -> (PathBuf, Option<String>, bool) {
    const USAGE: &str = "usage: ui_snapshots <output dir> [--only <substring>] [--audit]";
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().expect(USAGE));
    let mut only = None;
    let mut audit = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--audit" => audit = true,
            "--only" => only = Some(args.next().expect("--only needs a substring")),
            other => panic!("unknown argument {other}; {USAGE}"),
        }
    }
    (out, only, audit)
}

fn main() -> eframe::Result<()> {
    // Names this build in the binary, so a script can tell a copy of it from another branch's
    // build of the same example in a shared target directory.
    std::hint::black_box("ledgerly-sheet-marker");
    // The setup captures create a company file; the wizard never overwrites one, so clear the last.
    let _ = std::fs::create_dir_all(format!("{SETUP_HOME}/Documents/Ledgerly"));
    // The home folder of every capture: `~/...` paths on screen resolve here, never in the
    // machine's home folder.
    let home = std::fs::canonicalize(SETUP_HOME).expect("the capture's home folder");
    ledgerly_app::ui::shown_path::show_paths_under(home.clone(), "~");
    ledgerly_app::screens::setup::set_home_override(home);
    // Every screen reads "today" from the sample's own date, as the mock does (CO.today).
    // 15:00, so Home greets in the afternoon as the mock does (the mock's clock is a Saturday afternoon).
    ledgerly_app::shell::navigate::set_clock_override(ledgerly_sample::today().unwrap(), 15);
    let _ = std::fs::remove_file(SETUP_FILE);
    let (out, only, audit) = parse_args();
    let entries: Vec<Shot> = if audit { audit_shots() } else { shots() }
        .into_iter()
        .filter(|s| {
            only.as_deref()
                .is_none_or(|needles| needles.split('|').any(|needle| s.label().contains(needle)))
        })
        .map(as_asked)
        .collect();
    assert!(!entries.is_empty(), "no entry matches --only {only:?}");
    std::fs::create_dir_all(&out).unwrap();
    // No image may show where the captures were taken: the output folder and its documents
    // folder show as ~/Documents/Ledgerly and ~/Documents.
    ledgerly_app::ui::capture::show_capture_paths(&out);
    // Round s48: the folder `einvoice.exported` writes to (shown as ~/Documents/e-invoice), empty
    // at the start of every run so each theme's shot writes the same two files.
    let einvoice_out = out
        .join(ledgerly_app::ui::capture::CAPTURE_DOCUMENTS)
        .join("e-invoice");
    let _ = EINVOICE_OUT.set(einvoice_out);
    empty_einvoice_out(&mut ledgerly_app::AppCtx::default());
    use_capture_ocr(&out);
    use_capture_printers(&out);
    let company = entries[0].company;
    let (shell, stage, held) = company.shell(&out);
    let app = Snapshots {
        shell,
        out,
        shots: entries,
        index: 0,
        stage,
        frames: 0,
        inject: VecDeque::new(),
        gap: 0,
        image: Arc::new(Mutex::new(None)),
        company,
        reach_frames: 0,
        seek_presses: 0,
        held,
        files_held: None,
        named: Vec::new(),
        modifiers_held: false,
        scroll_at: None,
        local_paths: Vec::new(),
    };
    let size = window_size(app.shots.first().map_or("", |s| s.state));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Ledgerly snapshots")
            .with_inner_size(size),
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "Ledgerly snapshots",
        options,
        Box::new(|cc| {
            // Names the widgets, so a flow can click one by the name a screen reader is told.
            cc.egui_ctx.enable_accesskit();
            // Skeletons rest the band where the mock's frozen capture does (s28), so a capture
            // taken at any moment is the same.
            ledgerly_app::ui::skeleton::set_motion(
                &cc.egui_ctx,
                ledgerly_app::ui::skeleton::Motion::Fixed(
                    ledgerly_app::ui::skeleton::SETTLED_PHASE,
                ),
            );
            Ok(Box::new(app))
        }),
    )
}
