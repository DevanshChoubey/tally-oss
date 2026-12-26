//! The GST details of ledgers and stock items in the form [`crate::file_import`] reads (round
//! s80): the tags are the ones `stock::ledger_gst` and `stock::stock_item` read, with the sources
//! those functions cite (the product's "Schema Changes in GST Details" page,
//! <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-11-29 and
//! 2026-12-07). The spellings inside `GSTDETAILS.LIST` are derived, not observed in an export
//! (`pending` an observed capture).
//!
//! Only what reads back equal is written:
//! - a ledger's classification when it is taxable at a rate (the import keeps no other
//!   taxability), with its HSN or SAC, nature of transaction and reverse-charge mark;
//! - an item's HSN or SAC, and its dated rate entries when every entry is taxable at a rate, each
//!   with the reverse-charge mark (the import refuses a rate whose mark is not said).
//!
//! Everything else is returned as a reason, for [`crate::file_export::XmlExport::left_out`].
//! Not written either way: the CGST and SGST halves of a rate (the import reads the IGST rate of
//! the `Any` state), and an `APPLICABLEFROM` on a ledger (the books date none).

use ledgerly_core::{Date, Rate};
use ledgerly_model::{GstClassification, GstHistory, NatureOfTransaction, StockItem, Taxability};
use ledgerly_tally_xml::masters::RawElement;

use crate::file_export::{leaf, yes_no};

fn branch(name: &str, children: Vec<RawElement>) -> RawElement {
    RawElement {
        name: name.to_owned(),
        attributes: Vec::new(),
        text: String::new(),
        children,
    }
}

/// The product's label of a nature of transaction, as `stock::ledger_gst` reads it.
fn nature_label(nature: NatureOfTransaction) -> &'static str {
    match nature {
        NatureOfTransaction::SystemInferred => "System Inferred",
        NatureOfTransaction::ExportsTaxable => "Exports Taxable",
        NatureOfTransaction::ExportsLutBond => "Exports \u{2013} LUT/Bond",
        NatureOfTransaction::SalesToSezTaxable => "Sales to SEZ \u{2013} Taxable",
        NatureOfTransaction::SalesToSezLutBond => "Sales to SEZ \u{2013} LUT/Bond",
        NatureOfTransaction::DeemedExportsTaxable => "Deemed Exports Taxable",
        NatureOfTransaction::IntrastateDeemedExportsTaxable => "Intrastate Deemed Exports Taxable",
    }
}

/// The state-wise block of the whole (IGST) rate, for the `Any` state.
fn rate_block(rate: Rate) -> RawElement {
    branch(
        "STATEWISEDETAILS.LIST",
        vec![
            leaf("STATENAME", "Any"),
            branch(
                "RATEDETAILS.LIST",
                vec![
                    leaf("GSTRATEDUTYHEAD", "IGST"),
                    leaf("GSTRATE", rate.0.to_string()),
                ],
            ),
        ],
    )
}

fn hsn_block(hsn: &ledgerly_core::Hsn) -> RawElement {
    branch("HSNDETAILS.LIST", vec![leaf("HSNCODE", hsn.as_str())])
}

/// The tags of a ledger's GST classification.
///
/// # Errors
/// The reason, when the classification is not taxable at a rate: the import keeps no other
/// taxability, so writing it would read back as no classification.
pub(crate) fn ledger_tags(g: &GstClassification) -> Result<Vec<RawElement>, &'static str> {
    let (Taxability::Taxable, Some(rate)) = (g.taxability, g.rate_percent) else {
        return Err(
            "GST classification that is not taxable at a rate (the import reads only \
                    taxable ledgers with their rate)",
        );
    };
    let mut details = vec![leaf("TAXABILITY", "Taxable")];
    if let Some(nature) = g.nature {
        details.push(leaf("GSTNATUREOFTRANSACTION", nature_label(nature)));
    }
    details.push(leaf("ISREVERSECHARGEAPPLICABLE", yes_no(g.reverse_charge)));
    details.push(rate_block(rate));
    let mut out = vec![branch("GSTDETAILS.LIST", details)];
    if let Some(hsn) = &g.hsn {
        out.push(hsn_block(hsn));
    }
    Ok(out)
}

pub(crate) fn file_date(date: Date) -> String {
    format!(
        "{:04}{:02}{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// The rate of an entry that is taxable at a rate.
fn taxable_rate(h: &GstHistory) -> Option<Rate> {
    match h.taxability {
        Taxability::Taxable => h.rate_percent,
        Taxability::Exempt | Taxability::NilRated | Taxability::NonGst => None,
    }
}

/// The GST tags of a stock item and what of its GST details they leave out.
pub(crate) fn item_tags(item: &StockItem) -> (Vec<RawElement>, Vec<&'static str>) {
    let mut out = Vec::new();
    let mut lost = Vec::new();
    if let Some(hsn) = &item.hsn {
        out.push(hsn_block(hsn));
    }
    let rates: Vec<Option<Rate>> = item.gst_history.iter().map(taxable_rate).collect();
    if rates.iter().any(Option::is_none) {
        lost.push(
            "its dated GST rates (an entry that is not taxable at a rate cannot be read back, \
             and the others alone would give a wrong rate on some dates)",
        );
        if item.reverse_charge {
            lost.push("its reverse-charge mark (it is read with a dated rate)");
        }
        return (out, lost);
    }
    if item.gst_history.is_empty() && item.reverse_charge {
        lost.push("its reverse-charge mark (it is read with a dated rate, and it has none)");
    }
    for (entry, rate) in item.gst_history.iter().zip(rates) {
        let Some(rate) = rate else { continue };
        out.push(branch(
            "GSTDETAILS.LIST",
            vec![
                leaf("APPLICABLEFROM", file_date(entry.effective_from)),
                leaf("TAXABILITY", "Taxable"),
                leaf("ISREVERSECHARGEAPPLICABLE", yes_no(item.reverse_charge)),
                rate_block(rate),
            ],
        ));
    }
    (out, lost)
}
