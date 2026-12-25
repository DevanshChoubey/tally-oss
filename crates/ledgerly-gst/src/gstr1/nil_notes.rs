//! Credit notes with an exempt, nil-rated or non-GST line (round s111): which returns say where they
//! go, and which do not.
//!
//! All pages read 2026-12-25; the words are theirs.
//!
//! # GSTR-1: Table 8 or Table 9B, not settled
//!
//! For Table 9B:
//!
//! * FORM GSTR-1, instruction to Table 9B, with no kind of supply left out: "Credit and debit notes
//!   issued during the period shall be reported"; Table 7 has "Values shall be net of credit and
//!   debit notes" and Table 8 only "Supplies having no tax liability (Nil rated, exempted and
//!   non-GST supplies) shall be reported" (Notification 26/2022-Central Tax,
//!   <https://cbic-gst.gov.in/pdf/central-tax/ct26-2022.pdf>);
//! * FORM GSTR-9, instruction to row 5H: "Aggregate value of credit notes issued in respect of
//!   supplies declared in 5A, 5B, 5C, 5D, 5E and 5F shall be declared here. Table 9B of FORM GSTR-1
//!   may be used for filling up these details", 5D to 5F being the exempted, nil-rated and non-GST
//!   supplies (CGST Rules Part B,
//!   <https://cbic-gst.gov.in/pdf/CGST-Rules-2017-Part-B-Forms.pdf>).
//!
//! For Table 8:
//!
//! * the heading of Table 9: "Amendments to taxable outward supply details furnished in returns for
//!   earlier tax periods in Table 4, 5 and 6 [including debit and credit notes issued during current
//!   period ...]" (the same form as amended): exempt supplies are in Table 8, not in those;
//! * the portal fills GSTR-3B 3.1(c) and 3.1(e) from Table 8 alone, and says a credit note can take
//!   them below zero (FAQ 6 below);
//! * the portal fills row 5H of GSTR-9 with "all data belonging to `CreditNotes` of 5(a),5(b),5(c)",
//!   and 5D to 5F from the "NIL section" ("GST Portal - Known Issues & Suggested Solutions", issue
//!   43, <https://tutorial.gst.gov.in/offlineutilities/gsterrorandresolution/gstissuesandsuggestedsolutions.pdf>);
//! * the portal manual gives a note to an unregistered person in Table 9B only the types "B2CL,
//!   exports without payment and exports with payment"
//!   (<https://tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm>, 7.4).
//!
//! The texts disagree and none speaks of the case, so such a line is put in neither table: the note
//! needs correction, Table 8 is shown before it, and the reason says what to decide on the portal.
//! The rest of the note is settled: its taxable lines go to Table 9B or 7, and it is in Tables 12,
//! 13 and 14(a) ("the supplies reported in any table from 4 to 10", either way).
//!
//! # GSTR-3B 3.1(c) and 3.1(e): net, settled
//!
//! GSTR-3B help, FAQ 6 (<https://tutorial.gst.gov.in/userguide/returns/GSTR3B.htm>), in the one cell
//! that stands beside the rows 3.1(a), 3.1(b), 3.1(c), 3.1(e) and 3.2: "Negative values may arise in
//! these tables due to credit notes and downward amendment of outward supplies". The form's
//! instruction 1 agrees, though its words are of taxable supplies: "Value of Taxable Supplies = Value
//! of invoices + value of Debit Notes - value of credit notes" (CGST Rules Part B), the column of all
//! these rows being "Total Taxable value". This does not turn on the table of GSTR-1,
//! so [`crate::gstr3b`] takes the note off whatever GSTR-1 can say.
//!
//! # GSTR-9 5D to 5F and 5H: apart, settled
//!
//! The instruction of row 5H above puts these notes in 5H, so 5D to 5F are before them. "For FY
//! 2017-18, 2018-19 and 2019-20, the registered person shall have an option to fill Table 5A to 5F
//! net of credit notes" was carried on to 2023-24 (Notifications 14/2022, 38/2023 and 12/2024): an
//! option, not taken here. As the portal does not fill 5H with them, the user enters it.
//!
//! # A debit note raised on a customer
//!
//! One with such a line is refused whole (the `debit` module): the same two GSTR-1 tables are in
//! question, and FAQ 6 speaks of credit notes only.

use ledgerly_core::Paise;

use super::{Ctx, LineClass, NilClass, NilKey, UntaxedNote};
use crate::GstError;

/// The exempt, nil-rated and non-GST lines of a credit note, which GSTR-1 has no settled table for.
pub(super) struct Unsettled {
    /// The row of Table 8 of the note's recipient and place of supply.
    pub(super) key: NilKey,
    /// Nil-rated, exempt and non-GST value, in the order of Table 8's columns.
    pub(super) amounts: [Paise; 3],
    /// The total and the reason.
    pub(super) note: UntaxedNote,
}

const fn row_words(key: NilKey) -> &'static str {
    match key {
        NilKey::InterB2b => "8A, inter-State to registered persons",
        NilKey::IntraB2b => "8B, intra-State to registered persons",
        NilKey::InterB2c => "8C, inter-State to unregistered persons",
        NilKey::IntraB2c => "8D, intra-State to unregistered persons",
    }
}

/// The unsettled lines of the credit note of `c`, whose place in Table 8 is `key`; `None` when it
/// has none.
pub(super) fn unsettled(
    c: &Ctx<'_>,
    classes: &[LineClass],
    key: NilKey,
) -> Result<Option<Unsettled>, GstError> {
    let (mut nil_rated, mut exempt, mut non_gst) = (Paise::ZERO, Paise::ZERO, Paise::ZERO);
    let mut found = false;
    for (line, class) in c.breakup.lines.iter().zip(classes) {
        let LineClass::Nil(class) = class else {
            continue;
        };
        let sum = match class {
            NilClass::NilRated => &mut nil_rated,
            NilClass::Exempt => &mut exempt,
            NilClass::NonGst => &mut non_gst,
        };
        *sum = sum.checked_add(line.taxable)?;
        found = true;
    }
    if !found {
        return Ok(None);
    }
    let value = nil_rated.checked_add(exempt)?.checked_add(non_gst)?;
    let parts: Vec<String> = [
        ("nil-rated", nil_rated),
        ("exempt", exempt),
        ("non-GST", non_gst),
    ]
    .iter()
    .filter(|(_, p)| !p.is_zero())
    .map(|(word, p)| format!("{word} supplies of Rs {}", p.to_rupees()))
    .collect();
    let reason = format!(
        "unsupported: credit note {} takes back {}, and the official texts do not settle its table in GSTR-1: FORM GSTR-9 row 5H looks for such a note in Table 9B, while Table 9 is headed for the supplies of Tables 4, 5 and 6 and the portal fills GSTR-3B 3.1(c) and 3.1(e) from Table 8 alone. Table 8 here is before this amount. On the portal, either enter Table 8 ({}) less this amount or enter the note in Table 9B; in both cases enter 3.1(c) and 3.1(e) of GSTR-3B as worked out here, net of the note",
        c.v.number.as_deref().unwrap_or_default().trim(),
        parts.join(" and "),
        row_words(key),
    );
    Ok(Some(Unsettled {
        key,
        amounts: [nil_rated, exempt, non_gst],
        note: UntaxedNote { value, reason },
    }))
}
