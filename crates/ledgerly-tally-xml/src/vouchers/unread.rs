//! The vouchers of a document that could not be read, beside those that were (round s111).

use ledgerly_core::Date;

use super::{RawNode, TVoucher, each_voucher, opt_string, parse_tally_date, voucher_from_node};
use crate::{TallyXmlError, XmlWarning};

/// A `VOUCHER` element that could not be read as a voucher: what it says of itself, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadVoucher {
    /// Its GUID, when the file carries one.
    pub guid: Option<String>,
    /// Its voucher type name; empty when it has none.
    pub voucher_type: String,
    /// Its number.
    pub number: Option<String>,
    /// Its date, when that can be read.
    pub date: Option<Date>,
    /// Why it could not be read.
    pub error: TallyXmlError,
}

impl UnreadVoucher {
    pub(super) fn of(node: &RawNode, error: TallyXmlError) -> Self {
        let text = |tag: &str| opt_string(node.children.iter().find(|c| c.name == tag));
        let attr = node.attrs.iter().find(|(k, _)| k == "VCHTYPE");
        UnreadVoucher {
            guid: text("GUID"),
            voucher_type: text("VOUCHERTYPENAME")
                .or_else(|| attr.map(|(_, v)| v.clone()))
                .unwrap_or_default(),
            number: text("VOUCHERNUMBER"),
            date: text("DATE").and_then(|d| parse_tally_date(&d).ok()),
            error,
        }
    }
}

/// The vouchers of a document read one by one ([`read_vouchers`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReadVouchers {
    /// The vouchers read, in document order.
    pub vouchers: Vec<TVoucher>,
    /// Those that could not be read, in document order.
    pub unread: Vec<UnreadVoucher>,
    /// What the reader has to say of the rest.
    pub warnings: Vec<XmlWarning>,
}

/// [`super::parse_vouchers_xml`] that lists a voucher it cannot read and goes on with the next one (round
/// s111), so that one voucher does not hide all the others.
///
/// # Errors
/// [`TallyXmlError::Xml`] and [`TallyXmlError::Truncated`] as for [`super::parse_vouchers_xml`]: what
/// follows such a place in the document is not known.
pub fn read_vouchers(text: &str) -> Result<ReadVouchers, TallyXmlError> {
    let mut out = ReadVouchers::default();
    each_voucher(text, &mut |node| {
        match voucher_from_node(node) {
            Ok(v) => out.vouchers.push(v),
            Err(e) => out.unread.push(UnreadVoucher::of(node, e)),
        }
        Ok(())
    })?;
    Ok(out)
}
