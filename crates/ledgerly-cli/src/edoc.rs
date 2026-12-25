//! `ledgerly edoc ...`: e-invoice and e-way bill files and records (round s23).
//!
//! Every command opens an existing company file. The JSON commands print to standard output or
//! write `--out` atomically; the record commands write one audited event each. Times are IST.

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use ledgerly_api::{
    Api, EInvoiceExportResult, EInvoiceSection, EwbCancelReason, EwbExtendReason, EwbExtension,
    EwbTransport, IrnCancelReason, IrnSource, NoteMovement, SubSupplyType, TransMode, VehicleType,
    parse_ewb_response, parse_irp_response, portal_time,
};
use ledgerly_core::{Outcome, VoucherId};

use crate::gstins::parse_gstin;
use crate::{EXIT_COULD_NOT_RUN, open_company, parse_date, write_atomic};

/// The `edoc` subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum EdocCmd {
    /// Write the e-invoice JSON of a sales invoice, credit note, debit note raised on a customer or
    /// (`--self-invoice`) the invoice issued for a reverse-charge purchase
    /// (with Part B of its e-way bill in `EwbDtls` when transport is given).
    Einvoice(EinvoiceArgs),
    /// Record the IRP's Generate IRN response (JSON) for an invoice.
    IrnResponse(IrnResponseArgs),
    /// Record the IRNs of a bulk-generation result file (CSV).
    IrnBulk(IrnBulkArgs),
    /// Record an IRN typed in from the portal.
    IrnManual(IrnManualArgs),
    /// Write the Cancel IRN request; with `--record`, record the cancellation.
    IrnCancel(IrnCancelArgs),
    /// Write the invoices pending generation in a period into the IRP's bulk upload files in a
    /// folder, and record the export (they move from Pending to Exported in the report).
    Export(ExportArgs),
    /// The e-invoice status report of a period.
    Report(ReportArgs),
    /// Show or set the date e-invoicing applies to the company from.
    ApplicableFrom(ApplicableFromArgs),
    /// Write the e-way bill JSON of a sales invoice, or with `--delivery-note` of a delivery note.
    Ewb(EwbArgs),
    /// Record the e-way bill system's Generate response (JSON) for an invoice.
    EwbRecord(EwbRecordArgs),
    /// Record that an invoice's e-way bill was cancelled on the portal.
    EwbCancel(EwbCancelArgs),
    /// Record that an invoice's e-way bill was extended on the portal.
    EwbExtend(EwbExtendArgs),
    /// Show or set the company's UPI address (printed as a payment QR code on sales invoices).
    UpiAddress(UpiArgs),
}

/// The voucher a command is about.
#[derive(Debug, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one command-line flag, and the flags exclude each other"
)]
pub(crate) struct Target {
    /// The company file.
    file: PathBuf,
    /// The invoice, credit note, debit note or delivery note number.
    #[arg(long)]
    number: String,
    /// A credit note rather than a sales invoice.
    #[arg(long)]
    credit_note: bool,
    /// A debit note raised on a customer rather than a sales invoice.
    #[arg(long, conflicts_with = "credit_note")]
    debit_note: bool,
    /// A delivery note rather than a sales invoice: its e-way bill goes as a delivery challan.
    #[arg(long, conflicts_with_all = ["credit_note", "debit_note"])]
    delivery_note: bool,
    /// The invoice the company issued for a reverse-charge purchase, by that invoice's number.
    #[arg(long, conflicts_with_all = ["credit_note", "debit_note", "delivery_note"])]
    self_invoice: bool,
    /// The company's GSTIN the document is of, when several of its GSTINs have the number.
    #[arg(long, conflicts_with = "self_invoice")]
    gstin: Option<String>,
}

/// Part B of an e-way bill.
#[derive(Debug, Args)]
pub(crate) struct TransportArgs {
    /// Mode of transport.
    #[arg(long, value_enum)]
    mode: Option<Mode>,
    /// Approximate distance in km (0 to 4000).
    #[arg(long, default_value_t = 0)]
    distance: u32,
    /// Vehicle number (road).
    #[arg(long)]
    vehicle: Option<String>,
    /// Over-dimensional cargo.
    #[arg(long)]
    over_dimensional: bool,
    /// Transporter GSTIN or TRANSIN.
    #[arg(long)]
    transporter_id: Option<String>,
    /// Transporter name.
    #[arg(long)]
    transporter_name: Option<String>,
    /// Transport document number (rail, air, ship).
    #[arg(long)]
    doc_no: Option<String>,
    /// Transport document date (YYYY-MM-DD).
    #[arg(long)]
    doc_date: Option<String>,
}

/// Mode of transport.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum Mode {
    /// Road.
    Road,
    /// Rail.
    Rail,
    /// Air.
    Air,
    /// Ship.
    Ship,
}

/// Arguments of `edoc einvoice`.
#[derive(Debug, Args)]
pub(crate) struct EinvoiceArgs {
    #[command(flatten)]
    target: Target,
    #[command(flatten)]
    transport: TransportArgs,
    /// Write the JSON here instead of standard output.
    #[arg(long)]
    out: Option<PathBuf>,
    /// Record that the file of `--out` was exported for IRN generation: the invoice moves from
    /// Pending to Exported in the report.
    #[arg(long, requires = "out")]
    record: bool,
}

/// Arguments of `edoc irn-response`.
#[derive(Debug, Args)]
pub(crate) struct IrnResponseArgs {
    #[command(flatten)]
    target: Target,
    /// The response JSON file.
    #[arg(long)]
    response: PathBuf,
}

/// Arguments of `edoc irn-bulk`.
#[derive(Debug, Args)]
pub(crate) struct IrnBulkArgs {
    /// The company file.
    file: PathBuf,
    /// The bulk result CSV.
    #[arg(long)]
    result: PathBuf,
}

/// Arguments of `edoc irn-manual`.
#[derive(Debug, Args)]
pub(crate) struct IrnManualArgs {
    #[command(flatten)]
    target: Target,
    /// The 64-character IRN.
    #[arg(long)]
    irn: String,
    /// The acknowledgement number.
    #[arg(long)]
    ack_no: u64,
    /// The acknowledgement date, "YYYY-MM-DD HH:MM:SS" (IST).
    #[arg(long)]
    ack_date: String,
}

/// A Cancel IRN reason (`CnlRsn`).
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum IrnReason {
    /// 1: Duplicate.
    Duplicate,
    /// 2: Data entry mistake.
    DataEntryMistake,
    /// 3: Order cancelled.
    OrderCancelled,
    /// 4: Others.
    Others,
}

/// Arguments of `edoc irn-cancel`.
#[derive(Debug, Args)]
pub(crate) struct IrnCancelArgs {
    #[command(flatten)]
    target: Target,
    /// The reason.
    #[arg(long, value_enum)]
    reason: IrnReason,
    /// The remark (up to 100 characters).
    #[arg(long, default_value = "")]
    remark: String,
    /// Record the cancellation (done on the IRP) instead of writing the request.
    #[arg(long)]
    record: bool,
}

/// Arguments of `edoc report`.
#[derive(Debug, Args)]
pub(crate) struct ReportArgs {
    /// The company file.
    file: PathBuf,
    /// First day (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day (YYYY-MM-DD).
    #[arg(long)]
    to: String,
}

/// Arguments of `edoc export`.
#[derive(Debug, Args)]
pub(crate) struct ExportArgs {
    /// The company file.
    file: PathBuf,
    /// First day (YYYY-MM-DD).
    #[arg(long)]
    from: String,
    /// Last day (YYYY-MM-DD).
    #[arg(long)]
    to: String,
    /// The folder to write to; it must exist, and a file already there is not overwritten.
    #[arg(long)]
    folder: PathBuf,
    /// Only the documents of this number (repeat for several), also ones exported before. Without
    /// it, every one pending generation.
    #[arg(long)]
    number: Vec<String>,
}

/// Arguments of `edoc applicable-from`.
#[derive(Debug, Args)]
pub(crate) struct ApplicableFromArgs {
    /// The company file.
    file: PathBuf,
    /// Set the date (YYYY-MM-DD), or `none` to clear it.
    #[arg(long)]
    set: Option<String>,
}

/// What a delivery note's goods are moving for (the sub supply type of its delivery challan).
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum NoteSub {
    /// Others: a branch with another GSTIN, or any other movement; needs `--description`.
    Others,
    /// For own use: to the company's own GSTIN.
    ForOwnUse,
    /// Job work: to a job worker with another GSTIN, or an unregistered one.
    JobWork,
    /// SKD, CKD or lots.
    SkdCkd,
    /// Line sales: to the company's own GSTIN, up to 300 km.
    LineSales,
    /// Recipient not known: to the company's own GSTIN.
    RecipientNotKnown,
    /// Exhibition or fairs: to the company's own GSTIN.
    ExhibitionOrFairs,
}

impl NoteSub {
    fn sub_supply(self) -> SubSupplyType {
        match self {
            NoteSub::Others => SubSupplyType::Others,
            NoteSub::ForOwnUse => SubSupplyType::ForOwnUse,
            NoteSub::JobWork => SubSupplyType::JobWork,
            NoteSub::SkdCkd => SubSupplyType::SkdCkd,
            NoteSub::LineSales => SubSupplyType::LineSales,
            NoteSub::RecipientNotKnown => SubSupplyType::RecipientNotKnown,
            NoteSub::ExhibitionOrFairs => SubSupplyType::ExhibitionOrFairs,
        }
    }
}

/// Arguments of `edoc ewb`.
#[derive(Debug, Args)]
pub(crate) struct EwbArgs {
    #[command(flatten)]
    target: Target,
    #[command(flatten)]
    transport: TransportArgs,
    /// With `--delivery-note`: what the goods move for. Never worked out from the party; left out,
    /// a note whose purpose is job work takes Job work, and any other note needs it.
    #[arg(long, value_enum)]
    sub_supply: Option<NoteSub>,
    /// With `--sub-supply others`: what the movement is, up to 20 characters.
    #[arg(long)]
    description: Option<String>,
    /// Write the JSON here instead of standard output.
    #[arg(long)]
    out: Option<PathBuf>,
}

/// Arguments of `edoc ewb-record`.
#[derive(Debug, Args)]
pub(crate) struct EwbRecordArgs {
    #[command(flatten)]
    target: Target,
    /// The Generate response JSON file.
    #[arg(long)]
    response: PathBuf,
    /// The distance the e-way bill was generated with, km; an extension is checked against it.
    #[arg(long)]
    distance: Option<u32>,
}

/// An e-way bill cancel reason (`cancelRsnCode`).
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum EwbCancel {
    /// 1: Duplicate.
    Duplicate,
    /// 2: Order cancelled.
    OrderCancelled,
    /// 3: Data entry mistake.
    DataEntryMistake,
    /// 4: Others.
    Others,
}

/// Arguments of `edoc ewb-cancel`.
#[derive(Debug, Args)]
pub(crate) struct EwbCancelArgs {
    #[command(flatten)]
    target: Target,
    /// The reason.
    #[arg(long, value_enum)]
    reason: EwbCancel,
    /// The remark (up to 50 characters).
    #[arg(long, default_value = "")]
    remark: String,
}

/// An extension reason (`extnRsnCode`).
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum EwbExtend {
    /// 1: Natural calamity.
    NaturalCalamity,
    /// 2: Law and order situation.
    LawAndOrder,
    /// 4: Transshipment.
    Transshipment,
    /// 5: Accident.
    Accident,
    /// 99: Others.
    Others,
}

/// Arguments of `edoc ewb-extend`.
#[derive(Debug, Args)]
pub(crate) struct EwbExtendArgs {
    #[command(flatten)]
    target: Target,
    /// The reason.
    #[arg(long, value_enum)]
    reason: EwbExtend,
    /// The remark.
    #[arg(long, default_value = "")]
    remark: String,
    /// Where the goods are now.
    #[arg(long)]
    from_place: String,
    /// The distance still to travel, km.
    #[arg(long)]
    remaining_km: u32,
    /// The distance the e-way bill was generated with, km; default: the one kept with the bill.
    #[arg(long)]
    original_km: Option<u32>,
    /// The new validity the portal gave, "DD/MM/YYYY hh:mm:ss AM" (IST).
    #[arg(long)]
    valid_until: String,
}

/// Arguments of `edoc upi-address`.
#[derive(Debug, Args)]
pub(crate) struct UpiArgs {
    /// The company file.
    file: PathBuf,
    /// Set the address (`name@handle`), or `none` to clear it.
    #[arg(long)]
    set: Option<String>,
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

macro_rules! take {
    ($e:expr) => {
        match value($e) {
            Ok(v) => v,
            Err(code) => return Ok(code),
        }
    };
}

/// The schema's document type of the voucher `t` names: `CRN`, `DBN` or `INV`.
fn document_kind(t: &Target) -> &'static str {
    if t.credit_note {
        "CRN"
    } else if t.debit_note {
        "DBN"
    } else {
        "INV"
    }
}

fn voucher(api: &Api, t: &Target) -> anyhow::Result<Outcome<VoucherId>> {
    let own = t.gstin.as_deref().map(parse_gstin).transpose()?;
    if t.delivery_note {
        return api
            .delivery_note_voucher_of(&t.number, own.as_ref())
            .context("cannot read the vouchers");
    }
    if t.self_invoice {
        return api
            .rcm_purchase_of_invoice(&t.number)
            .context("cannot read the vouchers");
    }
    let kind = document_kind(t);
    api.einvoice_voucher_of(kind, &t.number, own.as_ref())
        .context("cannot read the vouchers")
}

fn transport(t: &TransportArgs) -> anyhow::Result<Option<EwbTransport>> {
    let given = t.mode.is_some() || t.vehicle.is_some() || t.transporter_id.is_some();
    if !given {
        return Ok(None);
    }
    Ok(Some(EwbTransport {
        transporter_id: t.transporter_id.clone(),
        transporter_name: t.transporter_name.clone(),
        mode: t.mode.map(|m| match m {
            Mode::Road => TransMode::Road,
            Mode::Rail => TransMode::Rail,
            Mode::Air => TransMode::Air,
            Mode::Ship => TransMode::Ship,
        }),
        distance_km: t.distance,
        doc_no: t.doc_no.clone(),
        doc_date: t
            .doc_date
            .as_deref()
            .map(|d| parse_date("--doc-date", d))
            .transpose()?,
        vehicle_no: t.vehicle.clone(),
        vehicle_type: t.vehicle.as_ref().map(|_| {
            if t.over_dimensional {
                VehicleType::OverDimensional
            } else {
                VehicleType::Regular
            }
        }),
    }))
}

fn emit(out: Option<&PathBuf>, json: &str) -> anyhow::Result<ExitCode> {
    match out {
        Some(path) => write_atomic(path, json.as_bytes())?,
        None => println!("{json}"),
    }
    Ok(ExitCode::SUCCESS)
}

fn read(path: &PathBuf) -> anyhow::Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
}

/// Runs one `edoc` command.
///
/// # Errors
/// Any failure that stops the command from running.
pub(crate) fn run(cmd: &EdocCmd) -> anyhow::Result<ExitCode> {
    match cmd {
        EdocCmd::Einvoice(a) => {
            let mut api = open_company(&a.target.file)?;
            let id = take!(voucher(&api, &a.target)?);
            let json = match transport(&a.transport)? {
                None => api.einvoice_json(id),
                Some(t) => api.einvoice_json_with_ewb(id, &t),
            }
            .context("the e-invoice export failed")?;
            let json = take!(json);
            let written = emit(a.out.as_ref(), &json)?;
            if a.record
                && let Some(path) = &a.out
            {
                if take!(api.record_einvoice_exported(id, &json, path)?) {
                    println!("Recorded the export.");
                } else {
                    println!("The voucher already has an IRN, so no export is recorded.");
                }
            }
            Ok(written)
        }
        EdocCmd::IrnResponse(a) => {
            let mut api = open_company(&a.target.file)?;
            let id = take!(voucher(&api, &a.target)?);
            let answer = parse_irp_response(&read(&a.response)?)
                .map_err(|e| anyhow!("the response cannot be read: {e}"))?;
            take!(api.record_irn(id, &answer, IrnSource::ApiResponse)?);
            println!("Recorded IRN {} (Ack No. {}).", answer.irn, answer.ack_no);
            Ok(ExitCode::SUCCESS)
        }
        EdocCmd::IrnBulk(a) => irn_bulk(a),
        EdocCmd::IrnManual(a) => {
            let mut api = open_company(&a.target.file)?;
            let id = take!(voucher(&api, &a.target)?);
            let at =
                ledgerly_api::ist_time("--ack-date", &a.ack_date).map_err(|e| anyhow!("{e}"))?;
            take!(api.record_irn_manual(id, &a.irn, a.ack_no, at)?);
            println!("Recorded IRN {}.", a.irn);
            Ok(ExitCode::SUCCESS)
        }
        EdocCmd::IrnCancel(a) => irn_cancel(a),
        EdocCmd::Export(a) => export(a),
        EdocCmd::Report(a) => report(a),
        EdocCmd::ApplicableFrom(a) => applicable_from(a),
        EdocCmd::Ewb(a) => ewb(a),
        EdocCmd::EwbRecord(a) => {
            let mut api = open_company(&a.target.file)?;
            let id = take!(voucher(&api, &a.target)?);
            let answer = parse_ewb_response(&read(&a.response)?)
                .map_err(|e| anyhow!("the response cannot be read: {e}"))?;
            take!(api.record_ewb_with_distance(id, &answer, a.distance)?);
            println!("Recorded e-way bill {}.", answer.ewb_no);
            Ok(ExitCode::SUCCESS)
        }
        EdocCmd::EwbCancel(a) => ewb_cancel(a),
        EdocCmd::EwbExtend(a) => ewb_extend(a),
        EdocCmd::UpiAddress(a) => upi_address(a),
    }
}

/// `edoc ewb`: the e-way bill JSON of a sales invoice, or of a delivery note with the sub supply
/// type the user gave, or the one the note's purpose gives.
fn ewb(a: &EwbArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&a.target.file)?;
    let id = take!(voucher(&api, &a.target)?);
    let t = transport(&a.transport)?.unwrap_or(EwbTransport {
        transporter_id: None,
        transporter_name: None,
        mode: None,
        distance_km: a.transport.distance,
        doc_no: None,
        doc_date: None,
        vehicle_no: None,
        vehicle_type: None,
    });
    if !a.target.delivery_note {
        if a.sub_supply.is_some() {
            return Err(anyhow!(
                "--sub-supply is for a delivery note (add --delivery-note)"
            ));
        }
        return emit(a.out.as_ref(), &take!(api.eway_bill_json(id, &t)?));
    }
    let movement = if let Some(sub) = a.sub_supply {
        NoteMovement {
            sub_supply: sub.sub_supply(),
            description: a.description.clone(),
        }
    } else {
        let purpose = take!(api.delivery_note_purpose(id)?);
        NoteMovement::from_purpose(purpose).ok_or_else(|| {
            anyhow!(
                "a delivery note needs --sub-supply (what the note says it is for does not give one)"
            )
        })?
    };
    emit(
        a.out.as_ref(),
        &take!(api.delivery_note_eway_bill_json(id, &t, &movement)?),
    )
}

fn irn_cancel(a: &IrnCancelArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company(&a.target.file)?;
    let id = take!(voucher(&api, &a.target)?);
    let reason = match a.reason {
        IrnReason::Duplicate => IrnCancelReason::Duplicate,
        IrnReason::DataEntryMistake => IrnCancelReason::DataEntryMistake,
        IrnReason::OrderCancelled => IrnCancelReason::OrderCancelled,
        IrnReason::Others => IrnCancelReason::Others,
    };
    if a.record {
        take!(api.record_irn_cancelled(id, reason, &a.remark)?);
        println!("Recorded the IRN cancelled.");
        Ok(ExitCode::SUCCESS)
    } else {
        emit(None, &take!(api.irn_cancel_json(id, reason, &a.remark)?))
    }
}

/// `edoc export`: the bulk upload files of the pending invoices, or of the numbers given.
fn export(a: &ExportArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company(&a.file)?;
    let from = parse_date("--from", &a.from)?;
    let to = parse_date("--to", &a.to)?;
    let r = take!(api.einvoice_report(from, to)?);
    let ids: Vec<VoucherId> = if a.number.is_empty() {
        r.rows
            .iter()
            .filter(|row| row.section == EInvoiceSection::Pending)
            .map(|row| row.voucher)
            .collect()
    } else {
        for number in &a.number {
            if !r.rows.iter().any(|row| row.number == number.trim()) {
                return Err(anyhow!(
                    "no document numbered {number} is in the e-invoice report of the period; \
                     nothing was written"
                ));
            }
        }
        r.rows
            .iter()
            .filter(|row| a.number.iter().any(|n| n.trim() == row.number))
            .map(|row| row.voucher)
            .collect()
    };
    if ids.is_empty() {
        println!("No invoice is pending generation; nothing was written.");
        return Ok(ExitCode::SUCCESS);
    }
    for row in &take!(api.export_einvoices(from, to, &ids, &a.folder)?) {
        match &row.result {
            EInvoiceExportResult::Written(path) => {
                println!("{}: written to {}", row.number, path.display());
            }
            EInvoiceExportResult::NotWritten(why) => {
                println!("{}: not written: {why}", row.number);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn report(a: &ReportArgs) -> anyhow::Result<ExitCode> {
    let api = open_company(&a.file)?;
    let from = parse_date("--from", &a.from)?;
    let to = parse_date("--to", &a.to)?;
    let r = take!(api.einvoice_report(from, to)?);
    println!("e-Invoicing applicable from {}", r.applicable_from);
    for section in EInvoiceSection::ALL {
        println!("{}: {}", section.label(), r.count(section));
        for row in r.rows.iter().filter(|row| row.section == section) {
            println!(
                "  {} {} {} {} {}",
                row.date, row.doc_type, row.number, row.party, row.detail
            );
        }
    }
    println!("Not e-invoices (unregistered buyers): {}", r.not_applicable);
    Ok(ExitCode::SUCCESS)
}

fn applicable_from(a: &ApplicableFromArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company(&a.file)?;
    if let Some(set) = &a.set {
        let date = if set == "none" {
            None
        } else {
            Some(parse_date("--set", set)?)
        };
        take!(api.set_einvoice_applicable_from(date)?);
    }
    match api.einvoice_applicable_from()? {
        Some(d) => println!("e-Invoicing applicable from {d}"),
        None => println!("e-Invoicing applicable from: not set"),
    }
    Ok(ExitCode::SUCCESS)
}

fn ewb_extend(a: &EwbExtendArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company(&a.target.file)?;
    let id = take!(voucher(&api, &a.target)?);
    let reason = match a.reason {
        EwbExtend::NaturalCalamity => EwbExtendReason::NaturalCalamity,
        EwbExtend::LawAndOrder => EwbExtendReason::LawAndOrder,
        EwbExtend::Transshipment => EwbExtendReason::Transshipment,
        EwbExtend::Accident => EwbExtendReason::Accident,
        EwbExtend::Others => EwbExtendReason::Others,
    };
    let until = portal_time(&a.valid_until)
        .ok_or_else(|| anyhow!("--valid-until must be DD/MM/YYYY hh:mm:ss AM (IST)"))?;
    let extension = EwbExtension {
        reason,
        remark: a.remark.clone(),
        from_place: a.from_place.clone(),
        remaining_km: a.remaining_km,
        original_km: a.original_km,
        valid_until: until,
    };
    take!(api.record_ewb_extension(id, &extension)?);
    println!("Recorded the e-way bill extended to {}.", a.valid_until);
    Ok(ExitCode::SUCCESS)
}

fn ewb_cancel(a: &EwbCancelArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company(&a.target.file)?;
    let id = take!(voucher(&api, &a.target)?);
    let reason = match a.reason {
        EwbCancel::Duplicate => EwbCancelReason::Duplicate,
        EwbCancel::OrderCancelled => EwbCancelReason::OrderCancelled,
        EwbCancel::DataEntryMistake => EwbCancelReason::DataEntryMistake,
        EwbCancel::Others => EwbCancelReason::Others,
    };
    take!(api.record_ewb_cancelled(id, reason, &a.remark)?);
    println!("Recorded the e-way bill cancelled.");
    Ok(ExitCode::SUCCESS)
}

fn upi_address(a: &UpiArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company(&a.file)?;
    if let Some(set) = &a.set {
        let addr = (set != "none").then_some(set.as_str());
        take!(api.set_upi_address(addr)?);
    }
    match api.upi_address()? {
        Some(addr) => println!("UPI address: {addr}"),
        None => println!("UPI address: none"),
    }
    Ok(ExitCode::SUCCESS)
}

fn irn_bulk(a: &IrnBulkArgs) -> anyhow::Result<ExitCode> {
    let mut api = open_company(&a.file)?;
    let rows = take!(api.import_irp_bulk(&read(&a.result)?)?);
    for r in &rows {
        match &r.result {
            Ok(_) => println!("row {}: {} recorded", r.row, r.doc_no),
            Err(why) => println!("row {}: {} not recorded: {why}", r.row, r.doc_no),
        }
    }
    Ok(ExitCode::SUCCESS)
}
