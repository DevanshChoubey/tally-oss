//! PDF rendering. **Card PR2** implements this module.
//!
//! Frozen interface (plan card PR2):
//!
//! ```text
//! pub fn render_invoice(t: &Template, v: &Voucher, books: &Books, gst: &StoredGst) -> Result<Vec<u8>, PrintError>;
//! ```
//!
//! The renderer prints a sales invoice, credit note or debit note on the page size and in the
//! block order of a [`Template`]. It adds no figure of its own: every number comes from the
//! voucher's stored GST and lines, and the totals are checked against the amount posted to the
//! party ledger before they are shown (rule A1). What it cannot print it refuses with
//! [`PrintError::Unsupported`], never a blank or a guess:
//!
//! * a character no built-in font has;
//! * a voucher that is not a sales invoice, credit note or debit note, is cancelled, or is an
//!   optional credit or debit note (an optional sale prints as a Proforma Invoice, round s56);
//! * a GSTIN of the company whose address is not entered, or a composition registration;
//! * item or tax tables that cannot be tied to the stored GST (stored GST lines carry no HSN, and
//!   item lines carry no tax rate, so an HSN or rate column is printed only when one code or one
//!   rate covers the whole invoice);
//! * a `upi_qr` block when no payee is given (use [`render_invoice_with_upi`]).
//!
//! The PDF is written uncompressed so that the text stays extractable and the output is
//! byte-for-byte the same for the same input.

mod data {
    //! The facts an invoice prints, read from the voucher and the books (card PR2).
    //!
    //! Every figure printed here comes from the voucher's stored GST and lines, never from a template
    //! (rule A1). Before any total is shown it is checked against the amount posted to the party
    //! ledger, and the item lines are checked against the stored taxable value; a mismatch is an error
    //! that names the voucher, not a number.

    use std::collections::BTreeSet;

    use ledgerly_core::format::{amount_in_words, format_inr};
    use ledgerly_core::{Date, Decimal, DrCr, Paise, Rate};
    use ledgerly_model::cash_buyer;
    use ledgerly_model::{
        Address, BaseVoucherKind, Books, ForexTarget, GstLine, GstRegistration, InventoryLine,
        Ledger, PartyDetails, RegistrationType, StockItem, StoredGst, TaxLedgerKind, Unit, Voucher,
        VoucherStatus, registration_address, registrations_for,
    };

    use crate::template::{ItemColumn, PrintError, Slot, TaxColumn};

    /// The value of taxable supply from which an invoice names an unregistered buyer's address:
    /// "fifty thousand rupees or more" (CGST Rules, rule 46(e)).
    const ADDRESS_NEEDED_FROM: Paise = Paise::new(5_000_000);

    /// The kind of document a voucher prints as.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum DocKind {
        TaxInvoice,
        /// A sale of nothing but exempt supplies: CGST Act s.31(3)(c), "a registered person
        /// supplying exempted goods or services or both ... shall issue, instead of a tax invoice,
        /// a bill of supply", with the particulars of rule 49.
        BillOfSupply,
        /// Taxable and exempt supplies on one paper to an unregistered person (rule 46A).
        InvoiceCumBill,
        /// An optional sale (round s56): help.tallysolutions.com/print-invoices-reports/, read
        /// 2026-12-08: "If the voucher is marked as optional, then it will get printed as a
        /// Proforma Invoice."
        ProformaInvoice,
        CreditNote,
        DebitNote,
    }

    impl DocKind {
        fn title(self) -> &'static str {
            match self {
                Self::TaxInvoice => "Tax Invoice",
                Self::BillOfSupply => "Bill of Supply",
                Self::InvoiceCumBill => "Invoice-cum-Bill of Supply",
                Self::ProformaInvoice => "Proforma Invoice",
                Self::CreditNote => "Credit Note",
                Self::DebitNote => "Debit Note",
            }
        }

        fn number_label(self) -> &'static str {
            match self {
                Self::TaxInvoice | Self::InvoiceCumBill | Self::ProformaInvoice => "Invoice No",
                Self::BillOfSupply => "Bill of Supply No",
                Self::CreditNote => "Credit Note No",
                Self::DebitNote => "Debit Note No",
            }
        }
    }

    pub(super) fn unsupported(reason: impl Into<String>) -> PrintError {
        PrintError::Unsupported {
            reason: reason.into(),
        }
    }

    pub(super) fn missing(what: impl Into<String>) -> PrintError {
        PrintError::Render {
            reason: what.into(),
        }
    }

    fn overflow() -> PrintError {
        missing("an amount on the invoice is too large to add")
    }

    fn add(a: Paise, b: Paise) -> Result<Paise, PrintError> {
        a.checked_add(b).map_err(|_| overflow())
    }

    fn add_decimal(a: Decimal, b: Decimal) -> Result<Decimal, PrintError> {
        a.checked_add(b).ok_or_else(overflow)
    }

    pub(super) fn sum(values: impl IntoIterator<Item = Paise>) -> Result<Paise, PrintError> {
        values.into_iter().try_fold(Paise::ZERO, add)
    }

    pub(super) fn plain(d: Decimal) -> String {
        d.normalize().to_string()
    }

    pub(super) fn two_places(d: Decimal) -> String {
        let mut n = d.normalize();
        if n.scale() < 2 {
            n.rescale(2);
        }
        n.to_string()
    }

    pub(super) fn percent(rate: Rate) -> String {
        format!("{}%", plain(rate.0))
    }

    /// `dd-mm-yyyy`.
    pub(super) fn date_text(d: Date) -> String {
        format!("{:02}-{:02}-{}", d.day(), u8::from(d.month()), d.year())
    }

    pub(super) fn address_text(a: &Address) -> Option<String> {
        let mut parts: Vec<String> = a
            .lines
            .iter()
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect();
        if let Some(state) = a.state {
            parts.push(state.name().to_owned());
        }
        if let Some(pin) = a.pincode.as_deref().filter(|p| !p.trim().is_empty()) {
            parts.push(pin.trim().to_owned());
        }
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(", "))
        }
    }

    /// A party's number line: "GSTIN" with its GSTIN, or "UIN" with the UIN of a UN body, embassy
    /// or other notified person (CGST Rules rule 46: "GSTIN or UIN, if registered, of the
    /// recipient"; GST Council tax invoice flyer, read 2026-12-20). `label` names the voucher in a
    /// refusal.
    pub(super) fn party_number(
        details: &PartyDetails,
        label: &str,
    ) -> Result<(&'static str, String), PrintError> {
        if let Some(g) = &details.gstin {
            return Ok(("GSTIN", g.as_str().to_owned()));
        }
        match details.registration {
            RegistrationType::Unregistered | RegistrationType::Consumer => {
                Ok(("GSTIN", "Unregistered".to_owned()))
            }
            // A party outside India holds no GSTIN (CGST Act s.25 registers persons in India).
            RegistrationType::Overseas => Ok(("GSTIN", "Outside India".to_owned())),
            RegistrationType::Uin => details
                .uin
                .as_ref()
                .map(|u| ("UIN", u.as_str().to_owned()))
                .ok_or_else(|| {
                    missing(format!(
                        "{label}: the party is a UIN holder but has no UIN on its ledger"
                    ))
                }),
            RegistrationType::Regular | RegistrationType::Composition | RegistrationType::Sez => {
                Err(missing(format!(
                    "{label}: the party is registered but has no GSTIN on its ledger"
                )))
            }
        }
    }

    /// One tax component of a tax row.
    #[derive(Debug, Clone, Copy)]
    struct Component {
        rate: Rate,
        tax: Paise,
    }

    /// One head's own rate and the tax it gives on a [`TaxGroup`].
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct GroupTax {
        /// The head's own rate in percent.
        pub rate: Rate,
        /// The head's tax on the group, rounded once to the paisa.
        pub tax: Paise,
    }

    /// The item lines that share one HSN or SAC code and one rate, with the tax the engine works
    /// out on them. The stored GST lines carry neither an HSN nor an item link, so a tax table by
    /// HSN code is built from these; they are checked against the stored lines before use.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct TaxGroup {
        /// The HSN or SAC code.
        pub hsn: String,
        /// Positions in `Voucher::inventory_lines` of the lines in this group.
        pub lines: Vec<usize>,
        /// The value of the group's lines.
        pub taxable: Paise,
        /// Whether the lines are exempt supplies (CGST Act s.2(47): nil-rated, wholly exempt or
        /// non-taxable), which carry no tax and are not taxable value.
        pub exempt: bool,
        /// Central GST, when the supply is intra-state.
        pub central: Option<GroupTax>,
        /// State or union territory GST, when the supply is intra-state.
        pub state: Option<GroupTax>,
        /// Integrated GST, when the supply is inter-state.
        pub integrated: Option<GroupTax>,
    }

    impl TaxGroup {
        /// Whether any tax is charged on the group. A taxable group without tax is a supply under
        /// bond or a letter of undertaking.
        fn is_taxed(&self) -> bool {
            self.central.is_some() || self.state.is_some() || self.integrated.is_some()
        }
    }

    /// One row of the tax table: a taxable value and the tax on it.
    #[derive(Debug, Clone, Copy)]
    struct TaxRow {
        taxable: Paise,
        central: Option<Component>,
        state: Option<Component>,
        integrated: Option<Component>,
        cess: Option<Component>,
    }

    impl TaxRow {
        fn components(&self) -> [Option<Component>; 4] {
            [self.central, self.state, self.integrated, self.cess]
        }

        fn total_tax(&self) -> Result<Paise, PrintError> {
            sum(self.components().into_iter().flatten().map(|c| c.tax))
        }

        /// The GST rate of the row: central and state (or integrated), cess not included.
        fn gst_rate(&self) -> Result<Decimal, PrintError> {
            [self.central, self.state, self.integrated]
                .into_iter()
                .flatten()
                .try_fold(Decimal::ZERO, |a, c| add_decimal(a, c.rate.0))
        }
    }

    fn rate_cell(c: Option<Component>) -> String {
        c.map_or_else(|| "-".to_owned(), |c| percent(c.rate))
    }

    fn tax_cell(c: Option<Component>) -> String {
        c.map_or_else(|| "-".to_owned(), |c| format_inr(c.tax))
    }

    /// The cess of a row with its rate, "100.00 (1%)": rule 46(l) and (m) ask for both, and the
    /// table has one column for them.
    fn cess_cell(c: Option<Component>) -> String {
        match c {
            Some(c) if !c.rate.0.is_zero() => {
                format!("{} ({})", format_inr(c.tax), percent(c.rate))
            }
            Some(_) | None => tax_cell(c),
        }
    }

    /// Groups the stored tax lines into rows.
    ///
    /// Central and state (or union territory) lines with the same taxable value and rate make one
    /// row; each integrated line is a row; a cess line joins the one row with the same taxable
    /// value that has no cess. Two rows sharing that value make the cess ambiguous, and it is
    /// `Unsupported`: the stored lines carry no HSN or item link that says which row it belongs
    /// to. Anything else that does not pair up is `Unsupported` too.
    fn tax_rows(gst: &StoredGst) -> Result<Vec<TaxRow>, PrintError> {
        let mut central: Vec<&GstLine> = Vec::new();
        let mut state: Vec<&GstLine> = Vec::new();
        let mut integrated: Vec<&GstLine> = Vec::new();
        let mut cess: Vec<&GstLine> = Vec::new();
        for line in &gst.lines {
            match line.kind {
                TaxLedgerKind::Cgst => central.push(line),
                TaxLedgerKind::Sgst | TaxLedgerKind::Utgst => state.push(line),
                TaxLedgerKind::Igst => integrated.push(line),
                TaxLedgerKind::Cess => cess.push(line),
                TaxLedgerKind::Tds | TaxLedgerKind::Tcs | TaxLedgerKind::Other => {
                    return Err(unsupported(
                        "an invoice with TDS, TCS or other duty lines cannot be printed yet",
                    ));
                }
            }
        }
        let comp = |l: &GstLine| Component {
            rate: l.rate_percent,
            tax: l.tax,
        };
        let mut rows: Vec<TaxRow> = Vec::new();
        for c in central {
            let found = state
                .iter()
                .position(|s| s.taxable == c.taxable && s.rate_percent == c.rate_percent);
            let Some(at) = found else {
                return Err(unsupported(
                    "a central GST line has no state GST line of the same value and rate",
                ));
            };
            let s = state.remove(at);
            rows.push(TaxRow {
                taxable: c.taxable,
                central: Some(comp(c)),
                state: Some(comp(s)),
                integrated: None,
                cess: None,
            });
        }
        if !state.is_empty() {
            return Err(unsupported(
                "a state GST line has no central GST line of the same value and rate",
            ));
        }
        for i in integrated {
            rows.push(TaxRow {
                taxable: i.taxable,
                central: None,
                state: None,
                integrated: Some(comp(i)),
                cess: None,
            });
        }
        for c in cess {
            let candidates: Vec<usize> = rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.taxable == c.taxable && r.cess.is_none())
                .map(|(at, _)| at)
                .collect();
            let [at] = candidates.as_slice() else {
                return Err(unsupported(if candidates.is_empty() {
                    "a cess line does not match the taxable value of any tax row"
                } else {
                    "a cess line matches more than one tax row of the same taxable value; \
                     the stored lines do not say which row it belongs to"
                }));
            };
            let Some(row) = rows.get_mut(*at) else {
                return Err(unsupported(
                    "a cess line does not match the taxable value of any tax row",
                ));
            };
            row.cess = Some(comp(c));
        }
        Ok(rows)
    }

    /// An export or a supply to an SEZ unit or developer: which of the two endorsements of rule 46
    /// its invoice carries.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ZeroRated<'a> {
        /// Whether integrated tax is paid on it; `false` under bond or a letter of undertaking.
        pub on_payment: bool,
        /// The country of destination of an export, when the books hold it.
        pub country: Option<&'a str>,
    }

    impl ZeroRated<'_> {
        /// The words of the rule (third proviso, as substituted by Notification 17/2017-CT).
        fn endorsement(&self) -> &'static str {
            if self.on_payment {
                "SUPPLY MEANT FOR EXPORT/SUPPLY TO SEZ UNIT OR SEZ DEVELOPER FOR AUTHORISED \
                 OPERATIONS ON PAYMENT OF INTEGRATED TAX"
            } else {
                "SUPPLY MEANT FOR EXPORT/SUPPLY TO SEZ UNIT OR SEZ DEVELOPER FOR AUTHORISED \
                 OPERATIONS UNDER BOND OR LETTER OF UNDERTAKING WITHOUT PAYMENT OF INTEGRATED TAX"
            }
        }
    }

    /// The figures of the totals block.
    #[derive(Debug, Clone, Copy)]
    struct Totals {
        taxable: Paise,
        exempt: Paise,
        tax: Paise,
        round_off: Paise,
        grand: Paise,
    }

    /// A voucher ready to print, with the books it is read against.
    pub(super) struct Invoice<'a> {
        books: &'a Books,
        v: &'a Voucher,
        gst: &'a StoredGst,
        groups: &'a [TaxGroup],
        kind: DocKind,
    }

    impl<'a> Invoice<'a> {
        /// Checks that the voucher can print as a tax document at all.
        pub(super) fn new(
            books: &'a Books,
            v: &'a Voucher,
            gst: &'a StoredGst,
            groups: &'a [TaxGroup],
        ) -> Result<Self, PrintError> {
            let mut inv = Self {
                books,
                v,
                gst,
                groups,
                kind: DocKind::TaxInvoice,
            };
            match v.status {
                // An optional sale prints as a Proforma Invoice (`doc_kind`).
                VoucherStatus::Regular | VoucherStatus::PostDated | VoucherStatus::Optional => {}
                VoucherStatus::Cancelled => {
                    return Err(unsupported(format!(
                        "{}: a cancelled voucher is not printed",
                        inv.label()
                    )));
                }
            }
            if v.gst.as_ref().is_some_and(|stored| **stored != *gst) {
                return Err(missing(format!(
                    "{}: the GST given for printing differs from the GST stored on the voucher",
                    inv.label()
                )));
            }
            inv.kind = inv.doc_kind()?;
            inv.check_groups()?;
            Ok(inv)
        }

        /// Checks that the tax groups cover every item line once and add up, head by head, to
        /// the stored tax lines: a table that disagreed with the posting would be a wrong number.
        fn check_groups(&self) -> Result<(), PrintError> {
            if self.groups.is_empty() {
                return Ok(());
            }
            let bad = |why: &str| {
                unsupported(format!(
                    "{}: the tax by HSN code does not agree with the stored GST ({why})",
                    self.label()
                ))
            };
            let count = self.v.inventory_lines.len();
            let mut seen = vec![false; count];
            for g in self.groups {
                for at in &g.lines {
                    match seen.get_mut(*at) {
                        Some(flag) if !*flag => *flag = true,
                        Some(_) | None => {
                            return Err(bad("an item line is listed twice or not at all"));
                        }
                    }
                }
            }
            if seen.iter().any(|flag| !flag) {
                return Err(bad("an item line is in no group"));
            }
            let rows = tax_rows(self.gst)?;
            let heads = |pick: fn(&TaxRow) -> Option<Component>| -> Result<Paise, PrintError> {
                sum(rows.iter().filter_map(pick).map(|c| c.tax))
            };
            let from_groups =
                |pick: fn(&TaxGroup) -> Option<GroupTax>| -> Result<Paise, PrintError> {
                    sum(self.groups.iter().filter_map(pick).map(|c| c.tax))
                };
            let taxed = self.groups.iter().filter(|g| g.is_taxed());
            if sum(rows.iter().map(|r| r.taxable))? != sum(taxed.map(|g| g.taxable))?
                || heads(|r| r.central)? != from_groups(|g| g.central)?
                || heads(|r| r.state)? != from_groups(|g| g.state)?
                || heads(|r| r.integrated)? != from_groups(|g| g.integrated)?
            {
                return Err(bad("the taxable value or a head's total differs"));
            }
            Ok(())
        }

        fn label(&self) -> String {
            match &self.v.number {
                Some(n) => format!("voucher {n}"),
                None => format!("voucher id {}", self.v.id.0),
            }
        }

        fn doc_kind(&self) -> Result<DocKind, PrintError> {
            let vt = self
                .books
                .masters
                .voucher_types
                .get(&self.v.type_id)
                .ok_or_else(|| {
                    missing(format!(
                        "{}: its voucher type is not in the books",
                        self.label()
                    ))
                })?;
            let optional = self.v.status == VoucherStatus::Optional;
            match vt.base {
                BaseVoucherKind::Sales if optional => Ok(DocKind::ProformaInvoice),
                BaseVoucherKind::CreditNote | BaseVoucherKind::DebitNote if optional => {
                    Err(unsupported(format!(
                        "{}: an optional credit or debit note is not in the books and is not \
                         printed; only an optional sale prints, as a Proforma Invoice",
                        self.label()
                    )))
                }
                BaseVoucherKind::Sales => self.sale_kind(),
                BaseVoucherKind::CreditNote => Ok(DocKind::CreditNote),
                BaseVoucherKind::DebitNote => Ok(DocKind::DebitNote),
                BaseVoucherKind::Contra
                | BaseVoucherKind::Payment
                | BaseVoucherKind::Receipt
                | BaseVoucherKind::Journal
                | BaseVoucherKind::Purchase
                | BaseVoucherKind::Memorandum
                | BaseVoucherKind::ReversingJournal
                | BaseVoucherKind::ReceiptNote
                | BaseVoucherKind::DeliveryNote
                | BaseVoucherKind::RejectionIn
                | BaseVoucherKind::RejectionOut
                | BaseVoucherKind::StockJournal
                | BaseVoucherKind::PhysicalStock
                | BaseVoucherKind::SalesOrder
                | BaseVoucherKind::PurchaseOrder => Err(unsupported(format!(
                    "{}: only sales invoices, credit notes and debit notes can be printed",
                    self.label()
                ))),
            }
        }

        /// The document a sale prints as, by what it supplies. Without tax groups nothing says a
        /// line is exempt, and the sale is a tax invoice.
        fn sale_kind(&self) -> Result<DocKind, PrintError> {
            if self.groups.iter().all(|g| !g.exempt) {
                return Ok(DocKind::TaxInvoice);
            }
            if self.groups.iter().all(|g| g.exempt) {
                return Ok(DocKind::BillOfSupply);
            }
            // A UIN holder is not a registered person (CGST Act s.2(94)), nor is a person outside
            // India.
            let registered =
                self.party()?
                    .party_on(self.v.date)
                    .is_some_and(|p| match p.registration {
                        RegistrationType::Regular
                        | RegistrationType::Composition
                        | RegistrationType::Sez => true,
                        RegistrationType::Unregistered
                        | RegistrationType::Consumer
                        | RegistrationType::Overseas
                        | RegistrationType::Uin => false,
                    });
            if registered {
                return Err(unsupported(format!(
                    "{}: it has taxable and exempt items for a registered buyer. Section 31 of the \
                     CGST Act asks for a tax invoice for the taxable items and a bill of supply for \
                     the exempt ones, and rule 46A lets one document cover both only for an \
                     unregistered buyer; enter the exempt items as a sale of their own",
                    self.label()
                )));
            }
            Ok(DocKind::InvoiceCumBill)
        }

        /// The company's registration in force on the voucher date. A composition registration
        /// issues a bill of supply, which this renderer does not print.
        fn registration(&self) -> Result<&'a GstRegistration, PrintError> {
            // The voucher's own registration (round s110).
            let own = registrations_for(&self.books.company, self.v)
                .map_err(|e| unsupported(format!("{}: {e}", self.label())))?;
            let mut in_force = own.iter().filter(|r| r.effective_from <= self.v.date);
            let first = in_force.next().ok_or_else(|| {
                missing(format!(
                    "{}: the company has no GST registration in force on {}",
                    self.label(),
                    date_text(self.v.date)
                ))
            })?;
            // Refused here, so that no layout prints the invoice without it.
            registration_address(&self.books.company, first)
                .map_err(|e| unsupported(format!("{}: {e}", self.label())))?;
            if first.composition_on(self.v.date) {
                return Err(unsupported(format!(
                    "{}: a composition taxpayer issues a bill of supply, not a tax invoice",
                    self.label()
                )));
            }
            Ok(first)
        }

        /// The address of the registration the voucher is of: "name, address and Goods and Services
        /// Tax Identification Number of the supplier" (rule 46(a),
        /// <https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>, read
        /// 2026-12-25), each registration being a distinct person (CGST Act s.25(4)).
        fn own_address(&self) -> Result<String, PrintError> {
            let own = self.registration()?;
            let address = registration_address(&self.books.company, own)
                .map_err(|e| unsupported(format!("{}: {e}", self.label())))?;
            address_text(address).ok_or_else(|| missing("the company has no address"))
        }

        fn party(&self) -> Result<&'a Ledger, PrintError> {
            let id = self
                .v
                .party
                .ok_or_else(|| missing(format!("{}: it has no party", self.label())))?;
            self.books.masters.ledgers.get(&id).ok_or_else(|| {
                missing(format!(
                    "{}: its party ledger is not in the books",
                    self.label()
                ))
            })
        }

        /// The label and text a slot prints.
        pub(super) fn slot(&self, slot: Slot) -> Result<(&'static str, String), PrintError> {
            let company = &self.books.company;
            match slot {
                Slot::CompanyName => Ok((
                    "",
                    company
                        .mailing_name
                        .clone()
                        .unwrap_or_else(|| company.name.clone()),
                )),
                Slot::CompanyAddress => self.own_address().map(|a| ("", a)),
                Slot::CompanyGstin => Ok(("GSTIN", self.registration()?.gstin.as_str().to_owned())),
                Slot::DocumentTitle => {
                    self.registration()?;
                    Ok(("", self.kind.title().to_owned()))
                }
                Slot::VoucherNumber => self
                    .v
                    .number
                    .as_deref()
                    .map(|n| (self.kind.number_label(), n.to_owned()))
                    .ok_or_else(|| missing(format!("{}: it has no number yet", self.label()))),
                Slot::VoucherDate => Ok(("Date", date_text(self.v.date))),
                Slot::PartyName => Ok(("Name", self.party()?.name.clone())),
                Slot::PartyAddress => self
                    .party_address()?
                    .map(|a| ("Address", a))
                    .ok_or_else(|| missing(format!("{}: the party has no address", self.label()))),
                Slot::PartyGstin => self.party_gstin(),
                Slot::PlaceOfSupply => match self.v.place_of_supply {
                    Some(s) => Ok(("Place of supply", format!("{:02}-{}", s.get(), s.name()))),
                    // Goods exported to a party outside India: the place of supply is outside
                    // India (IGST Act s.11(a)), which no state code names.
                    None if self.overseas()? => Ok(("Place of supply", "Outside India".to_owned())),
                    None => Err(unsupported(format!(
                        "{}: the voucher has no place of supply to print",
                        self.label()
                    ))),
                },
                Slot::TaxableTotal => {
                    let totals = self.totals()?;
                    if self.is_bill_of_supply() {
                        return Ok(("Value of supply", format_inr(totals.exempt)));
                    }
                    Ok(("Taxable value", format_inr(totals.taxable)))
                }
                Slot::TaxTotal => Ok(("Total tax", format_inr(self.totals()?.tax))),
                Slot::RoundOff => Ok(("Round off", format_inr(self.totals()?.round_off))),
                Slot::GrandTotal => Ok(("Grand total", format_inr(self.totals()?.grand))),
            }
        }

        /// Whether the party is outside India.
        fn overseas(&self) -> Result<bool, PrintError> {
            Ok(self
                .party()?
                .party_on(self.v.date)
                .is_some_and(|p| p.registration == RegistrationType::Overseas))
        }

        /// The recipient's number line: see [`party_number`].
        fn party_gstin(&self) -> Result<(&'static str, String), PrintError> {
            if self.over_the_counter()? {
                return Ok(("GSTIN", "Unregistered".to_owned()));
            }
            let details = self.party()?.party_on(self.v.date).ok_or_else(|| {
                missing(format!("{}: the party has no party details", self.label()))
            })?;
            party_number(&details, &self.label())
        }

        /// Whether the party is Cash or a bank with no details of its own: a sale over the counter,
        /// to a buyer the books do not name, which the returns take as unregistered. Not when the
        /// source of an imported sale gave the buyer's GSTIN: that sale is held back.
        fn over_the_counter(&self) -> Result<bool, PrintError> {
            let party = self.party()?;
            let masters = &self.books.masters;
            Ok(party.party_on(self.v.date).is_none()
                && cash_buyer::is_money(masters, party.id)
                && cash_buyer::registered_buyer_note(masters, BaseVoucherKind::Sales, self.v)
                    .is_none())
        }

        fn party_address(&self) -> Result<Option<String>, PrintError> {
            Ok(self
                .party()?
                .party_on(self.v.date)
                .and_then(|p| address_text(&p.address)))
        }

        /// Whether `delivery` is the buyer's own address: the same words, read without regard to
        /// spaces, commas and case, in the same State. Rule 46(o) asks for an address of delivery
        /// only "where the same is different".
        pub(super) fn is_party_address(
            &self,
            delivery: &super::DeliveryAddress<'_>,
        ) -> Result<bool, PrintError> {
            let words = |text: &str| -> String {
                let kept = text.chars().filter(|c| !c.is_whitespace() && *c != ',');
                kept.flat_map(char::to_lowercase).collect()
            };
            let Some(details) = self.party()?.party_on(self.v.date) else {
                return Ok(false);
            };
            let lines = words(&details.address.lines.concat());
            let whole = address_text(&details.address).map(|a| words(&a));
            let typed = words(delivery.address);
            let same_state = details
                .state
                .or(details.address.state)
                .is_none_or(|s| s == delivery.state);
            Ok(same_state
                && !typed.is_empty()
                && (typed == lines || whole.is_some_and(|w| typed == w)))
        }

        /// Whether the document prints without the buyer's address, which the ledger does not have.
        /// CGST Rules (consolidated as amended up to 1 January 2022, the page
        /// [`Self::statements`] names): of an unregistered recipient, rule 46(e) asks for the name,
        /// address and State "where the value of the taxable supply is fifty thousand rupees or
        /// more", and 46(f) below that only where "the recipient requests that such details be
        /// recorded"; rule 49(d) asks a bill of supply for them "if registered". A credit or debit
        /// note has no such limit (rule 53(1A)(f)).
        ///
        /// # Errors
        /// The document needs the address: what the rule asks for and where to put it.
        pub(super) fn leaves_out_address(&self) -> Result<bool, PrintError> {
            if self.party_address()?.is_some() {
                return Ok(false);
            }
            let unregistered = self.over_the_counter()?
                || self.party()?.party_on(self.v.date).is_some_and(|p| {
                    matches!(
                        p.registration,
                        RegistrationType::Unregistered | RegistrationType::Consumer
                    )
                });
            if !unregistered {
                return Ok(false);
            }
            let rule = match self.kind {
                DocKind::BillOfSupply => return Ok(true),
                DocKind::TaxInvoice | DocKind::InvoiceCumBill | DocKind::ProformaInvoice => {
                    if self.totals()?.taxable < ADDRESS_NEEDED_FROM {
                        return Ok(true);
                    }
                    "rule 46(e) of the CGST Rules asks for the address and State of an unregistered \
                     buyer when the taxable value is 50,000 rupees or more"
                }
                DocKind::CreditNote | DocKind::DebitNote => {
                    "rule 53(1A)(f) of the CGST Rules asks for the address and State of an \
                     unregistered recipient on a credit or debit note"
                }
            };
            Err(missing(format!(
                "{}: the party has no address, and {rule}; make the buyer's own ledger the party, \
                 with its address",
                self.label()
            )))
        }

        /// Totals, checked against the stored lines and the amount posted to the party.
        fn totals(&self) -> Result<Totals, PrintError> {
            let rows = tax_rows(self.gst)?;
            // An invoice that charges no tax (an export under LUT or bond, IGST Act s.16(3)(a))
            // stores no tax line to carry a taxable value: its value is its items', and the
            // party check below still confirms the total.
            let exempt = sum(self.groups.iter().filter(|g| g.exempt).map(|g| g.taxable))?;
            let taxable = if self.gst.lines.is_empty() {
                sum(self.v.inventory_lines.iter().map(|l| l.amount))?
                    .checked_sub(exempt)
                    .map_err(|_| overflow())?
            } else {
                sum(rows.iter().map(|r| r.taxable))?
            };
            let value = add(taxable, exempt)?;
            let tax = sum(self.gst.lines.iter().map(|l| l.tax))?;
            let round_off = self.gst.round_off;
            let grand = add(add(value, tax)?, round_off)?;
            if !self.v.inventory_lines.is_empty() {
                let items = sum(self.v.inventory_lines.iter().map(|l| l.amount))?;
                if items != value {
                    return Err(unsupported(format!(
                        "{}: the item lines total {} but the stored taxable value is {}; \
                     charges added to the taxable value are not apportioned to items yet",
                        self.label(),
                        format_inr(items),
                        format_inr(value)
                    )));
                }
            }
            let party = self.v.party.ok_or_else(|| {
                unsupported(format!(
                    "{}: no party line confirms the total",
                    self.label()
                ))
            })?;
            // The side the document's total is posted on counts plus and the other minus, so a
            // balanced pair nets to nothing and an entry on the wrong side cannot stand in for the
            // total. A credit note takes the value back from the customer, who is credited; an
            // invoice and a debit note (to a customer or to a supplier) are debits.
            let side = match self.kind {
                DocKind::CreditNote => DrCr::Cr,
                DocKind::TaxInvoice
                | DocKind::BillOfSupply
                | DocKind::InvoiceCumBill
                | DocKind::ProformaInvoice
                | DocKind::DebitNote => DrCr::Dr,
            };
            let mut net: i64 = 0;
            for l in self.v.ledger_lines.iter().filter(|l| l.ledger == party) {
                let value = if l.amount.side == side {
                    l.amount.amount.get()
                } else {
                    l.amount.amount.get().checked_neg().ok_or_else(overflow)?
                };
                net = net.checked_add(value).ok_or_else(overflow)?;
            }
            if net != grand.get() {
                let (wrong, order) = match side {
                    DrCr::Dr => ("a net credit", "debits less credits"),
                    DrCr::Cr => ("a net debit", "credits less debits"),
                };
                let posted = if net < 0 {
                    wrong.to_owned()
                } else {
                    format_inr(Paise::new(net))
                };
                return Err(missing(format!(
                    "{}: the invoice totals {} but {} is posted to the party ledger ({order})",
                    self.label(),
                    format_inr(grand),
                    posted
                )));
            }
            Ok(Totals {
                taxable,
                exempt,
                tax,
                round_off,
                grand,
            })
        }

        /// The grand total in the party's foreign currency, `$ 100.00`, as the currency master
        /// writes it; `None` when the party's line has no amount in a foreign currency.
        ///
        /// "The Total Invoice Amount appears in both the base currency and the foreign currency"
        /// (help.tallysolutions.com/create-and-print-a-sales-invoice-with-foreign-currency/, read
        /// 2026-11-30): the foreign total is the amount the party's one line owes in that
        /// currency, whose rupee value [`Self::totals`] has checked against the grand total.
        pub(super) fn foreign_total(&self) -> Result<Option<(String, String)>, PrintError> {
            self.totals()?;
            let Some(party) = self.v.party else {
                return Ok(None);
            };
            let lines: Vec<usize> = self
                .v
                .ledger_lines
                .iter()
                .enumerate()
                .filter(|(_, l)| l.ledger == party)
                .map(|(i, _)| i)
                .collect();
            let foreign: Vec<_> = lines
                .iter()
                .filter_map(|i| u32::try_from(*i).ok())
                .filter_map(|i| self.v.forex_for(ForexTarget::Line(i)))
                .collect();
            let f = match (lines.as_slice(), foreign.as_slice()) {
                (_, []) => return Ok(None),
                ([_], [one]) => *one,
                (_, [_, ..]) => {
                    return Err(unsupported(format!(
                        "{}: the party has more than one line, so no one foreign amount is the \
                         invoice total",
                        self.label()
                    )));
                }
            };
            let c = self
                .books
                .masters
                .currencies
                .get(&f.currency)
                .ok_or_else(|| {
                    missing(format!(
                        "{}: the party's currency is not in the books",
                        self.label()
                    ))
                })?;
            let mut figure = f.amount.abs();
            if figure.round_dp(u32::from(c.decimal_places)) != figure {
                return Err(unsupported(format!(
                    "{}: {} {} has more decimal places than {} has",
                    self.label(),
                    c.symbol,
                    f.amount,
                    c.formal_name
                )));
            }
            figure.rescale(u32::from(c.decimal_places));
            let space = if c.space_between { " " } else { "" };
            let shown = if c.suffix_symbol {
                format!("{figure}{space}{}", c.symbol)
            } else {
                format!("{}{space}{figure}", c.symbol)
            };
            Ok(Some((format!("Grand total in {}", c.symbol), shown)))
        }

        /// The grand total.
        pub(super) fn grand_total(&self) -> Result<Paise, PrintError> {
            Ok(self.totals()?.grand)
        }

        /// The grand total in words.
        pub(super) fn words(&self) -> Result<String, PrintError> {
            Ok(amount_in_words(self.grand_total()?))
        }

        /// Whether the document is an invoice whose copies can be marked: rule 48 marks no copy of
        /// a credit or debit note, and a proforma invoice is not one. The rule does not ask for the
        /// marks on a bill of supply and does not forbid them.
        pub(super) fn has_marked_copies(&self) -> bool {
            match self.kind {
                DocKind::TaxInvoice | DocKind::BillOfSupply | DocKind::InvoiceCumBill => true,
                DocKind::ProformaInvoice | DocKind::CreditNote | DocKind::DebitNote => false,
            }
        }

        /// Whether rule 48 asks for marks on its copies: a tax invoice, one that is a bill of supply
        /// too included.
        pub(super) fn is_tax_invoice(&self) -> bool {
            match self.kind {
                DocKind::TaxInvoice | DocKind::InvoiceCumBill => true,
                DocKind::BillOfSupply
                | DocKind::ProformaInvoice
                | DocKind::CreditNote
                | DocKind::DebitNote => false,
            }
        }

        /// Whether the document is a bill of supply, which has no tax to show (rule 49).
        pub(super) fn is_bill_of_supply(&self) -> bool {
            self.kind == DocKind::BillOfSupply
        }

        /// The value of the exempt lines of a document that also has taxable value to show, or of
        /// a credit or debit note; `None` when there are none, and on a bill of supply, whose value
        /// they are.
        pub(super) fn exempt_value(&self) -> Result<Option<String>, PrintError> {
            let exempt = self.totals()?.exempt;
            Ok((exempt != Paise::ZERO && !self.is_bill_of_supply()).then(|| format_inr(exempt)))
        }

        /// The item columns this document prints: a bill of supply has no taxable value or rate of
        /// tax, and a line with a discount shows it, since its quantity times its rate is not its
        /// value.
        pub(super) fn shown_item_columns(&self, cols: &[ItemColumn]) -> Vec<ItemColumn> {
            let mut shown = cols.to_vec();
            if self.is_bill_of_supply() {
                shown.retain(|c| !matches!(c, ItemColumn::TaxableValue | ItemColumn::TaxRate));
            }
            let discounted = self
                .v
                .inventory_lines
                .iter()
                .any(|l| l.discount_percent.is_some_and(|d| !d.0.is_zero()));
            if discounted
                && !shown.contains(&ItemColumn::Discount)
                && let Some(at) = shown.iter().position(|c| *c == ItemColumn::Rate)
            {
                shown.insert(at.saturating_add(1), ItemColumn::Discount);
            }
            // The rate multiplies the billed quantity, so a line that has its own shows both.
            let billed = self
                .v
                .inventory_lines
                .iter()
                .any(|l| l.refs.billed.is_some());
            if billed
                && !shown.contains(&ItemColumn::BilledQuantity)
                && let Some(at) = shown.iter().position(|c| *c == ItemColumn::Quantity)
            {
                shown.insert(at.saturating_add(1), ItemColumn::BilledQuantity);
            }
            shown
        }

        /// The tax columns this document prints: the total tax holds the cess, so an invoice with
        /// cess shows it whatever the template names (rule 46(m)).
        pub(super) fn shown_tax_columns(&self, cols: &[TaxColumn]) -> Vec<TaxColumn> {
            let mut shown = cols.to_vec();
            let cess = self.gst.lines.iter().any(|l| l.kind == TaxLedgerKind::Cess);
            if cess && !shown.contains(&TaxColumn::CessAmount) {
                let at = shown.iter().position(|c| *c == TaxColumn::TotalTax);
                shown.insert(at.unwrap_or(shown.len()), TaxColumn::CessAmount);
            }
            shown
        }

        /// The party's State and its code, "29-Karnataka": rule 46(e) asks for the "name of the
        /// State and its code" of an unregistered recipient. The State is the one the tax is worked
        /// out by. `None` for a party outside India and one with no State.
        pub(super) fn party_state(&self) -> Result<Option<String>, PrintError> {
            let Some(details) = self.party()?.party_on(self.v.date) else {
                return Ok(None);
            };
            if details.registration == RegistrationType::Overseas {
                return Ok(None);
            }
            Ok(details
                .state
                .or(details.address.state)
                .map(|s| format!("{:02}-{}", s.get(), s.name())))
        }

        /// The statements the CGST Rules ask for besides the figures (consolidated Rules as amended
        /// up to 1 January 2022,
        /// <https://cbic-gst.gov.in/pdf/01012022-CGST-Rules-2017-amended_Part-A.pdf>, read
        /// 2026-12-21):
        /// * a tax invoice, "whether the tax is payable on reverse charge basis" (rule 46(p)), and
        ///   on an export or a supply to an SEZ the endorsement of rule 46's third proviso with the
        ///   country of destination;
        /// * a credit or debit note, "serial number(s) and date(s) of the corresponding tax
        ///   invoice(s) or, as the case may be, bill(s) of supply" (rule 53(1A)(g)), which the
        ///   books keep as the note's reference.
        pub(super) fn statements(&self, zero_rated: Option<&ZeroRated<'_>>) -> Vec<String> {
            let mut out = Vec::new();
            match self.kind {
                DocKind::TaxInvoice | DocKind::InvoiceCumBill => {
                    let payable = if self.v.reverse_charge { "Yes" } else { "No" };
                    out.push(format!("Tax payable on reverse charge: {payable}"));
                    if let Some(z) = zero_rated {
                        out.push(z.endorsement().to_owned());
                        if let Some(country) = z.country {
                            out.push(format!("Country of destination: {country}"));
                        }
                    }
                }
                DocKind::CreditNote | DocKind::DebitNote => {
                    let number = self.v.reference.as_deref().map_or("", str::trim);
                    let on = self.v.reference_date.map(date_text);
                    match (number.is_empty(), on) {
                        (false, Some(on)) => {
                            out.push(format!("Original invoice: {number} dated {on}"));
                        }
                        (false, None) => out.push(format!("Original invoice: {number}")),
                        (true, Some(on)) => out.push(format!("Original invoice dated {on}")),
                        (true, None) => {}
                    }
                }
                DocKind::BillOfSupply | DocKind::ProformaInvoice => {}
            }
            out
        }

        /// Whether the document asks the party to pay: an invoice of any kind, not a
        /// credit or debit note. Only these carry the company's bank
        /// details and terms.
        pub(super) fn asks_payment(&self) -> bool {
            match self.kind {
                DocKind::TaxInvoice
                | DocKind::BillOfSupply
                | DocKind::InvoiceCumBill
                | DocKind::ProformaInvoice => true,
                DocKind::CreditNote | DocKind::DebitNote => false,
            }
        }

        /// The voucher number, for a payment note.
        pub(super) fn number(&self) -> Option<&str> {
            self.v.number.as_deref()
        }

        fn item(&self, line: &InventoryLine) -> Result<&'a StockItem, PrintError> {
            self.books
                .masters
                .stock_items
                .get(&line.item)
                .ok_or_else(|| {
                    missing(format!(
                        "{}: a stock item is not in the books",
                        self.label()
                    ))
                })
        }

        fn unit(&self, line: &InventoryLine) -> Result<&'a Unit, PrintError> {
            self.books
                .masters
                .units
                .get(&line.unit)
                .ok_or_else(|| missing(format!("{}: a unit is not in the books", self.label())))
        }

        /// The single HSN or SAC of every item line.
        fn single_hsn(&self) -> Result<String, PrintError> {
            if !self.groups.is_empty() {
                return Err(unsupported(format!(
                    "{}: the single HSN code is not used when the tax is grouped by HSN",
                    self.label()
                )));
            }
            let mut codes = BTreeSet::new();
            for line in &self.v.inventory_lines {
                let item = self.item(line)?;
                let hsn = item.hsn.as_ref().ok_or_else(|| {
                    missing(format!(
                        "{}: item \"{}\" has no HSN or SAC code",
                        self.label(),
                        item.name
                    ))
                })?;
                codes.insert(hsn.as_str().to_owned());
            }
            let mut it = codes.into_iter();
            match (it.next(), it.next()) {
                (Some(one), None) => Ok(one),
                (None, _) => Err(unsupported(format!(
                    "{}: the tax table's HSN column needs item lines",
                    self.label()
                ))),
                (Some(_), Some(_)) => Err(unsupported(format!(
                    "{}: the tax table's HSN column with several HSN codes needs the HSN on each stored GST line",
                    self.label()
                ))),
            }
        }

        /// The GST rate of the invoice when it has exactly one tax row.
        fn single_rate(&self) -> Result<String, PrintError> {
            let rows = tax_rows(self.gst)?;
            match rows.as_slice() {
                [row] => Ok(format!("{}%", plain(row.gst_rate()?))),
                // No tax line at all: the invoice charges no GST (an export under LUT or bond).
                [] if self.gst.lines.is_empty() => Ok("0%".to_owned()),
                [] | [_, _, ..] => Err(unsupported(format!(
                    "{}: an item's GST rate needs a rate on each stored item line; this invoice has {} tax rows",
                    self.label(),
                    rows.len()
                ))),
            }
        }

        /// The GST rate of item line `at`, from the group it is in.
        fn group_rate(&self, at: usize) -> Result<String, PrintError> {
            let group = self
                .groups
                .iter()
                .find(|g| g.lines.contains(&at))
                .ok_or_else(|| {
                    missing(format!("{}: an item line is in no tax group", self.label()))
                })?;
            if group.exempt {
                return Ok("Nil".to_owned());
            }
            let total = [group.central, group.state, group.integrated]
                .into_iter()
                .flatten()
                .try_fold(Decimal::ZERO, |a, c| add_decimal(a, c.rate.0))?;
            Ok(format!("{}%", plain(total)))
        }

        /// Cells of the item table, one row per inventory line.
        pub(super) fn item_rows(
            &self,
            cols: &[ItemColumn],
        ) -> Result<Vec<Vec<String>>, PrintError> {
            if self.v.inventory_lines.is_empty() {
                return Err(unsupported(format!(
                    "{}: the item table needs item lines; accounting invoices are not printed yet",
                    self.label()
                )));
            }
            self.totals()?;
            let wants_rate = cols.contains(&ItemColumn::TaxRate);
            let single = if wants_rate && self.groups.is_empty() {
                self.single_rate()?
            } else {
                String::new()
            };
            let mut rows = Vec::with_capacity(self.v.inventory_lines.len());
            let mut serial: u32 = 0;
            for (at, line) in self.v.inventory_lines.iter().enumerate() {
                serial = serial.saturating_add(1);
                let rate = if wants_rate && !self.groups.is_empty() {
                    self.group_rate(at)?
                } else {
                    single.clone()
                };
                let exempt = self
                    .groups
                    .iter()
                    .any(|g| g.exempt && g.lines.contains(&at));
                let item = self.item(line)?;
                let unit = self.unit(line)?;
                let mut row = Vec::with_capacity(cols.len());
                for col in cols {
                    row.push(self.item_cell(*col, serial, (line, item, unit), (&rate, exempt))?);
                }
                rows.push(row);
            }
            Ok(rows)
        }

        fn item_cell(
            &self,
            col: ItemColumn,
            serial: u32,
            (line, item, unit): (&InventoryLine, &StockItem, &Unit),
            (rate, exempt): (&str, bool),
        ) -> Result<String, PrintError> {
            Ok(match col {
                ItemColumn::Serial => serial.to_string(),
                ItemColumn::Description => item.name.clone(),
                ItemColumn::Hsn => item
                    .hsn
                    .as_ref()
                    .map(|h| h.as_str().to_owned())
                    .ok_or_else(|| {
                        missing(format!(
                            "{}: item \"{}\" has no HSN or SAC code",
                            self.label(),
                            item.name
                        ))
                    })?,
                ItemColumn::Quantity => plain(line.qty.0),
                ItemColumn::BilledQuantity => plain(line.billed_qty().0),
                ItemColumn::Unit => unit.symbol.clone(),
                ItemColumn::Rate => two_places(line.rate.0),
                ItemColumn::Discount => line
                    .discount_percent
                    .map_or_else(|| "-".to_owned(), percent),
                ItemColumn::TaxableValue if exempt => "-".to_owned(),
                ItemColumn::TaxableValue | ItemColumn::Amount => format_inr(line.amount),
                ItemColumn::TaxRate => rate.to_owned(),
            })
        }

        /// Cells of the tax table, one row per HSN group.
        fn grouped_tax_rows(&self, cols: &[TaxColumn]) -> Result<Vec<Vec<String>>, PrintError> {
            let comp = |c: Option<GroupTax>| {
                c.map(|c| Component {
                    rate: c.rate,
                    tax: c.tax,
                })
            };
            let mut out = Vec::new();
            for g in self.groups.iter().filter(|g| !g.exempt) {
                let (central, state, integrated) =
                    (comp(g.central), comp(g.state), comp(g.integrated));
                let total = sum([central, state, integrated]
                    .into_iter()
                    .flatten()
                    .map(|c| c.tax))?;
                let mut cells = Vec::with_capacity(cols.len());
                for col in cols {
                    cells.push(match col {
                        TaxColumn::Hsn => g.hsn.clone(),
                        TaxColumn::TaxableValue => format_inr(g.taxable),
                        TaxColumn::CgstRate => rate_cell(central),
                        TaxColumn::CgstAmount => tax_cell(central),
                        TaxColumn::SgstRate => rate_cell(state),
                        TaxColumn::SgstAmount => tax_cell(state),
                        TaxColumn::IgstRate => rate_cell(integrated),
                        TaxColumn::IgstAmount => tax_cell(integrated),
                        TaxColumn::CessAmount => "-".to_owned(),
                        TaxColumn::TotalTax => format_inr(total),
                    });
                }
                out.push(cells);
            }
            Ok(out)
        }

        /// Cells of the tax table, one row per tax row.
        pub(super) fn tax_table_rows(
            &self,
            cols: &[TaxColumn],
        ) -> Result<Vec<Vec<String>>, PrintError> {
            self.totals()?;
            if !self.groups.is_empty() {
                return self.grouped_tax_rows(cols);
            }
            let hsn = if cols.contains(&TaxColumn::Hsn) {
                self.single_hsn()?
            } else {
                String::new()
            };
            let mut out = Vec::new();
            for row in tax_rows(self.gst)? {
                let mut cells = Vec::with_capacity(cols.len());
                for col in cols {
                    cells.push(match col {
                        TaxColumn::Hsn => hsn.clone(),
                        TaxColumn::TaxableValue => format_inr(row.taxable),
                        TaxColumn::CgstRate => rate_cell(row.central),
                        TaxColumn::CgstAmount => tax_cell(row.central),
                        TaxColumn::SgstRate => rate_cell(row.state),
                        TaxColumn::SgstAmount => tax_cell(row.state),
                        TaxColumn::IgstRate => rate_cell(row.integrated),
                        TaxColumn::IgstAmount => tax_cell(row.integrated),
                        TaxColumn::CessAmount => cess_cell(row.cess),
                        TaxColumn::TotalTax => format_inr(row.total_tax()?),
                    });
                }
                out.push(cells);
            }
            Ok(out)
        }
    }
}
mod page {
    //! Page layout and PDF writing for the invoice renderer (card PR2).
    //!
    //! All layout is whole points in `i32`, measured from the top-left of the page. Floats appear
    //! only at the `pdf-writer` boundary, converted from integers with `f32::from` (rule A3: no float
    //! arithmetic). Plain ASCII uses the built-in Helvetica and Helvetica-Bold fonts with
    //! `WinAnsiEncoding`; a line with any other character is drawn with embedded fonts
    //! ([`crate::shaped`]). A character no font has is reported as [`PrintError::Unsupported`]
    //! instead of being replaced (rule A1).

    use std::collections::BTreeSet;

    use pdf_writer::{Content, Filter, Name, Pdf, Rect, Ref, Str};
    use unicode_segmentation::UnicodeSegmentation;

    use crate::copies::{self, CopyLabel};
    use crate::logo::Logo;
    use crate::setup::{PrintSetup, setup_error};
    use crate::shaped;
    use crate::template::PrintError;

    /// Page margin in points.
    pub(super) const MARGIN: i32 = 36;
    /// Space kept free at the bottom of every page for the page number.
    const FOOTER: i32 = 28;
    /// Baseline of the words that say whose copy a page is, inside the top margin.
    const MARK: i32 = 24;
    /// Padding inside table cells.
    pub(super) const PAD: i32 = 3;
    /// Body text size.
    pub(super) const BODY: i32 = 10;
    /// Table text size.
    pub(super) const TABLE: i32 = 9;

    /// Advance widths of Helvetica for code points 32 to 126, in 1000ths of the font size.
    ///
    /// Provenance: recalled from the published Helvetica AFM metrics, not re-checked. They only
    /// affect where text is aligned and wrapped, never which characters are printed.
    const HELVETICA: [u16; 95] = [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278,
        278, // space to /
        556, 556, 556, 556, 556, 556, 556, 556, 556, 556, // 0 to 9
        278, 278, 584, 584, 584, 556, 1015, // : to @
        667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, // A to M
        722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, // N to Z
        278, 278, 278, 469, 556, 333, // [ to `
        556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, // a to m
        556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, // n to z
        334, 260, 334, 584, // { to ~
    ];

    /// Width used for a character outside the table (layout only; such text is refused earlier).
    const FALLBACK_WIDTH: u16 = 556;

    /// Converts a layout value to the `f32` the PDF writer takes, clamped to the `i16` range.
    fn pt(v: i32) -> f32 {
        let clamped = v.clamp(i32::from(i16::MIN), i32::from(i16::MAX));
        f32::from(i16::try_from(clamped).unwrap_or(0))
    }

    fn to_i32(n: usize) -> i32 {
        i32::try_from(n).unwrap_or(i32::MAX)
    }

    /// Width of `text` in points at `size`. Bold text is estimated 10 percent wider.
    pub(super) fn text_width(text: &str, size: i32, bold: bool) -> i32 {
        if let Some(units) = shaped::needed(text)
            .then(|| shaped::width(text, bold))
            .flatten()
        {
            return units.saturating_mul(size) / 1000;
        }
        let mut units: i32 = 0;
        for ch in text.chars() {
            let width = u8::try_from(ch)
                .ok()
                .and_then(|b| b.checked_sub(32))
                .and_then(|i| HELVETICA.get(usize::from(i)).copied())
                .unwrap_or(FALLBACK_WIDTH);
            units = units.saturating_add(i32::from(width));
        }
        if bold {
            units = units.saturating_add(units / 10);
        }
        units.saturating_mul(size) / 1000
    }

    /// Splits `text` into lines no wider than `max_width`, breaking at spaces and, for a word wider
    /// than the line, between characters. Explicit line breaks in `text` are kept.
    pub(super) fn wrap(text: &str, max_width: i32, size: i32, bold: bool) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.lines() {
            wrap_paragraph(paragraph, max_width, size, bold, &mut lines);
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }

    fn wrap_paragraph(text: &str, max_width: i32, size: i32, bold: bool, lines: &mut Vec<String>) {
        let mut current = String::new();
        for word in text.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if text_width(&candidate, size, bold) <= max_width {
                current = candidate;
                continue;
            }
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            if text_width(word, size, bold) <= max_width {
                word.clone_into(&mut current);
                continue;
            }
            // A letter is kept with its vowel signs and joined letters.
            for ch in word.graphemes(true) {
                let mut next = current.clone();
                next.push_str(ch);
                if text_width(&next, size, bold) > max_width && !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                    current.push_str(ch);
                } else {
                    current = next;
                }
            }
        }
        lines.push(current);
    }

    /// The width of the longest word of `text` in a table.
    pub(super) fn longest_word(text: &str, bold: bool) -> i32 {
        text.split_whitespace()
            .map(|word| text_width(word, TABLE, bold))
            .max()
            .unwrap_or(0)
    }

    /// Line height for text of `size`.
    pub(super) fn leading(size: i32) -> i32 {
        size.saturating_add(size / 4).saturating_add(1)
    }

    /// A document as printed: the PDF and the pages it was written from.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PrintedDocument {
        /// The PDF bytes.
        pub pdf: Vec<u8>,
        /// The pages of one copy, in order; with marked copies (round s110) those of each marked
        /// copy, one after another.
        pub pages: Vec<PageLayout>,
        /// How many times the PDF holds those pages (one copy after another).
        pub copies: u32,
        /// The copies marked, in order; empty for a document without marks.
        pub marks: Vec<CopyLabel>,
    }

    /// One page of a [`PrintedDocument`]. All values are whole points from the top-left.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PageLayout {
        /// Page width.
        pub width: i32,
        /// Page height.
        pub height: i32,
        /// What is drawn, in drawing order.
        pub items: Vec<PageItem>,
        /// The images, drawn under the items (round s110).
        pub images: Vec<PageImage>,
    }

    /// An image on a page: the company's logo.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PageImage {
        /// Left edge.
        pub x: i32,
        /// Top edge.
        pub y: i32,
        /// Width.
        pub w: i32,
        /// Height.
        pub h: i32,
        /// The image, stretched over that rectangle.
        pub logo: Logo,
    }

    /// The operations and images of one page.
    #[derive(Clone, Default)]
    struct Sheet {
        ops: Vec<Op>,
        images: Vec<PageImage>,
    }

    impl Sheet {
        /// The public view of this page.
        fn layout(&self, width: i32, height: i32) -> PageLayout {
            PageLayout {
                width,
                height,
                items: self.ops.iter().map(Op::item).collect(),
                images: self.images.clone(),
            }
        }
    }

    /// One thing drawn on a page, as written into the PDF.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum PageItem {
        /// A line of text (bold or regular).
        Text {
            /// Left edge.
            x: i32,
            /// Baseline, from the top of the page.
            baseline: i32,
            /// Font size.
            size: i32,
            /// Bold face.
            bold: bool,
            /// The text.
            text: String,
            /// The width the layout gave the text (right-aligned text ends at `x + width`).
            width: i32,
        },
        /// A horizontal rule.
        Rule {
            /// Left end.
            x1: i32,
            /// Right end.
            x2: i32,
            /// Height from the top of the page.
            y: i32,
        },
        /// A filled rectangle (a module of the QR code).
        Fill {
            /// Left edge.
            x: i32,
            /// Top edge.
            y: i32,
            /// Width.
            w: i32,
            /// Height.
            h: i32,
        },
    }

    /// One drawing operation on a page. Positions are in points from the top-left.
    #[derive(Clone)]
    enum Op {
        Text {
            x: i32,
            baseline: i32,
            size: i32,
            bold: bool,
            text: String,
        },
        Rule {
            x1: i32,
            x2: i32,
            y: i32,
        },
        Fill {
            x: i32,
            y: i32,
            w: i32,
            h: i32,
        },
    }

    impl Op {
        /// The public view of this operation.
        fn item(&self) -> PageItem {
            match self {
                Self::Text {
                    x,
                    baseline,
                    size,
                    bold,
                    text,
                } => PageItem::Text {
                    x: *x,
                    baseline: *baseline,
                    size: *size,
                    bold: *bold,
                    text: text.clone(),
                    width: text_width(text, *size, *bold),
                },
                Self::Rule { x1, x2, y } => PageItem::Rule {
                    x1: *x1,
                    x2: *x2,
                    y: *y,
                },
                Self::Fill { x, y, w, h } => PageItem::Fill {
                    x: *x,
                    y: *y,
                    w: *w,
                    h: *h,
                },
            }
        }
    }

    /// How a table column aligns its text.
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) enum Align {
        Left,
        Right,
    }

    /// A table column: heading, share of the width and alignment.
    pub(super) struct Column<'a> {
        pub(super) title: &'a str,
        pub(super) weight: i32,
        pub(super) align: Align,
    }

    fn push_text(
        ops: &mut Vec<Op>,
        x: i32,
        baseline: i32,
        size: i32,
        bold: bool,
        text: &str,
    ) -> Result<(), PrintError> {
        if shaped::needed(text) {
            shaped::check(text, bold)?;
        }
        ops.push(Op::Text {
            x,
            baseline,
            size,
            bold,
            text: text.to_owned(),
        });
        Ok(())
    }

    /// The page being laid out, top to bottom, with a new page started when one fills up.
    pub(super) struct Canvas {
        width: i32,
        height: i32,
        done: Vec<Sheet>,
        current: Vec<Op>,
        images: Vec<PageImage>,
        y: i32,
    }

    impl Canvas {
        /// A canvas of one empty page, `width` by `height` points.
        pub(super) fn new(width: i32, height: i32) -> Self {
            Self {
                width,
                height,
                done: Vec::new(),
                current: Vec::new(),
                images: Vec::new(),
                y: MARGIN,
            }
        }

        /// Width available between the margins.
        pub(super) fn content_width(&self) -> i32 {
            self.width.saturating_sub(MARGIN.saturating_mul(2))
        }

        /// X of the right margin.
        pub(super) fn right(&self) -> i32 {
            self.width.saturating_sub(MARGIN)
        }

        fn bottom(&self) -> i32 {
            self.height.saturating_sub(MARGIN).saturating_sub(FOOTER)
        }

        /// Puts the page being laid out with the finished ones.
        fn end_page(&mut self) {
            self.done.push(Sheet {
                ops: std::mem::take(&mut self.current),
                images: std::mem::take(&mut self.images),
            });
        }

        /// Prints `logo` at the left margin and moves below it.
        pub(super) fn logo(&mut self, logo: &Logo) {
            let (w, h) = logo.printed_size();
            self.ensure(h);
            self.images.push(PageImage {
                x: MARGIN,
                y: self.y,
                w,
                h,
                logo: logo.clone(),
            });
            self.skip(h);
        }

        /// Moves down `n` points.
        pub(super) fn skip(&mut self, n: i32) {
            self.y = self.y.saturating_add(n);
        }

        /// Starts a new page when `h` more points do not fit; returns whether it did.
        pub(super) fn ensure(&mut self, h: i32) -> bool {
            if self.y.saturating_add(h) > self.bottom() && self.y > MARGIN {
                self.end_page();
                self.y = MARGIN;
                true
            } else {
                false
            }
        }

        /// Prints `text` at `x` on the current line (the line is `size` tall, not yet advanced).
        pub(super) fn text_at(
            &mut self,
            x: i32,
            size: i32,
            bold: bool,
            text: &str,
        ) -> Result<(), PrintError> {
            let baseline = self.y.saturating_add(size);
            push_text(&mut self.current, x, baseline, size, bold, text)
        }

        /// Prints wrapped text from the left margin, one line after another.
        pub(super) fn paragraph(
            &mut self,
            text: &str,
            size: i32,
            bold: bool,
        ) -> Result<(), PrintError> {
            for line in wrap(text, self.content_width(), size, bold) {
                self.ensure(leading(size));
                self.text_at(MARGIN, size, bold, &line)?;
                self.skip(leading(size));
            }
            Ok(())
        }

        /// Prints wrapped text against the right margin.
        pub(super) fn right_lines(
            &mut self,
            text: &str,
            size: i32,
            bold: bool,
        ) -> Result<(), PrintError> {
            for line in wrap(text, self.content_width(), size, bold) {
                self.ensure(leading(size));
                let x = self.right().saturating_sub(text_width(&line, size, bold));
                self.text_at(x, size, bold, &line)?;
                self.skip(leading(size));
            }
            Ok(())
        }

        /// Prints `label` at the left margin and `value` against the right margin on one line.
        pub(super) fn label_value(
            &mut self,
            label: &str,
            value: &str,
            size: i32,
            bold: bool,
        ) -> Result<(), PrintError> {
            self.ensure(leading(size));
            self.text_at(MARGIN, size, bold, label)?;
            let x = self
                .right()
                .saturating_sub(text_width(value, size, bold))
                .max(MARGIN);
            self.text_at(x, size, bold, value)?;
            self.skip(leading(size));
            Ok(())
        }

        fn rule(&mut self) {
            let (x1, x2, y) = (MARGIN, self.right(), self.y);
            self.current.push(Op::Rule { x1, x2, y });
        }

        /// Draws a square-module code with its top-left at the current line.
        ///
        /// `modules` holds `side * side` entries, row by row, `true` for a dark module.
        pub(super) fn modules(
            &mut self,
            modules: &[bool],
            side: usize,
            module: i32,
        ) -> Result<(), PrintError> {
            if side == 0 || modules.len() != side.saturating_mul(side) {
                return Err(PrintError::Render {
                    reason: "the QR code is not square".to_owned(),
                });
            }
            let total = to_i32(side).saturating_mul(module);
            self.ensure(total);
            let mut y = self.y;
            for row in modules.chunks(side) {
                let mut x = MARGIN;
                for dark in row {
                    if *dark {
                        self.current.push(Op::Fill {
                            x,
                            y,
                            w: module,
                            h: module,
                        });
                    }
                    x = x.saturating_add(module);
                }
                y = y.saturating_add(module);
            }
            self.y = y;
            Ok(())
        }

        fn column_widths(&self, cols: &[Column<'_>]) -> Vec<i32> {
            let total: i32 = cols
                .iter()
                .fold(0_i32, |a, c| a.saturating_add(c.weight.max(1)));
            let width = self.content_width();
            let mut used = 0_i32;
            let mut widths = Vec::with_capacity(cols.len());
            for (n, col) in cols.iter().enumerate() {
                let w = if n.saturating_add(1) == cols.len() {
                    width.saturating_sub(used)
                } else {
                    width.saturating_mul(col.weight.max(1)) / total.max(1)
                };
                used = used.saturating_add(w);
                widths.push(w);
            }
            widths
        }

        /// Prints a table: a heading row and then `rows`. A row that does not fit starts a new page,
        /// which repeats the heading. Every row must have one cell per column.
        pub(super) fn table(
            &mut self,
            cols: &[Column<'_>],
            rows: &[Vec<String>],
        ) -> Result<(), PrintError> {
            self.table_styled(cols, rows, &[])
        }

        /// As [`Canvas::table`], but no word, code or figure outside the widest column is broken over
        /// two lines while that column can give up the room: a figure in two parts reads as two
        /// figures (round s110).
        pub(super) fn table_unbroken(
            &mut self,
            cols: &[Column<'_>],
            rows: &[Vec<String>],
        ) -> Result<(), PrintError> {
            let mut widths = self.column_widths(cols);
            for (n, col) in cols.iter().enumerate() {
                let title = longest_word(col.title, true);
                let cells = rows.iter().filter_map(|row| row.get(n));
                let need = cells
                    .map(|cell| longest_word(cell, false))
                    .fold(title, i32::max)
                    .saturating_add(PAD.saturating_mul(2));
                let have = widths.get(n).copied().unwrap_or(need);
                let widest = (0..widths.len()).max_by_key(|at| widths.get(*at).copied());
                let Some(from) = widest.filter(|at| *at != n && need > have) else {
                    continue;
                };
                // The widest column keeps at least half of its room.
                let spare = widths.get(from).copied().unwrap_or(0) / 2;
                let more = need.saturating_sub(have).min(spare);
                for (at, by) in [(n, more), (from, more.saturating_neg())] {
                    if let Some(w) = widths.get_mut(at) {
                        *w = w.saturating_add(by);
                    }
                }
            }
            self.table_rows(cols, &widths, rows, &[])
        }

        /// As [`Canvas::table`], with `bold_rows` saying which rows print bold (none when empty,
        /// otherwise one entry per row).
        pub(super) fn table_styled(
            &mut self,
            cols: &[Column<'_>],
            rows: &[Vec<String>],
            bold_rows: &[bool],
        ) -> Result<(), PrintError> {
            if !bold_rows.is_empty() && bold_rows.len() != rows.len() {
                return Err(PrintError::Render {
                    reason: "the table has a different number of row styles than rows".to_owned(),
                });
            }
            let widths = self.column_widths(cols);
            self.table_rows(cols, &widths, rows, bold_rows)
        }

        fn table_rows(
            &mut self,
            cols: &[Column<'_>],
            widths: &[i32],
            rows: &[Vec<String>],
            bold_rows: &[bool],
        ) -> Result<(), PrintError> {
            let heading: Vec<String> = cols.iter().map(|c| c.title.to_owned()).collect();
            self.table_row(cols, widths, &heading, true, false)?;
            for (n, row) in rows.iter().enumerate() {
                let bold = bold_rows.get(n).copied().unwrap_or(false);
                if row.len() != cols.len() {
                    return Err(PrintError::Render {
                        reason: "a table row has a different number of cells than columns"
                            .to_owned(),
                    });
                }
                self.table_row(cols, widths, row, false, bold)?;
            }
            Ok(())
        }

        fn table_row(
            &mut self,
            cols: &[Column<'_>],
            widths: &[i32],
            cells: &[String],
            heading: bool,
            bold_row: bool,
        ) -> Result<(), PrintError> {
            let bold = heading || bold_row;
            let wrapped: Vec<Vec<String>> = cells
                .iter()
                .zip(widths)
                .map(|(t, w)| wrap(t, w.saturating_sub(PAD.saturating_mul(2)), TABLE, bold))
                .collect();
            let lines = wrapped.iter().map(Vec::len).max().unwrap_or(1);
            let height = to_i32(lines)
                .saturating_mul(leading(TABLE))
                .saturating_add(PAD.saturating_mul(2));
            // The heading is checked for room too, so it never ends a page with its rows on the
            // next one. A data row that breaks the page repeats the heading on the new page.
            let broke = self.ensure(height.saturating_add(leading(TABLE)));
            if broke && !heading {
                let titles: Vec<String> = cols.iter().map(|c| c.title.to_owned()).collect();
                self.table_row(cols, widths, &titles, true, false)?;
            }
            let mut x0 = MARGIN;
            for ((col, width), lines) in cols.iter().zip(widths).zip(&wrapped) {
                let mut baseline = self.y.saturating_add(PAD).saturating_add(TABLE);
                for line in lines {
                    let x = match col.align {
                        Align::Left => x0.saturating_add(PAD),
                        Align::Right => x0
                            .saturating_add(*width)
                            .saturating_sub(PAD)
                            .saturating_sub(text_width(line, TABLE, bold)),
                    };
                    push_text(&mut self.current, x, baseline, TABLE, bold, line)?;
                    baseline = baseline.saturating_add(leading(TABLE));
                }
                x0 = x0.saturating_add(*width);
            }
            self.skip(height);
            self.rule();
            Ok(())
        }

        /// [`Canvas::finish_marked`] for a document no rule gives marked copies.
        pub(super) fn finish(self, setup: &PrintSetup) -> Result<PrintedDocument, PrintError> {
            copies::chosen(setup.copy_labels.as_deref().unwrap_or(&[]), &[])?;
            self.finish_marked(setup, &[])
        }

        /// Adds the page numbers and writes the document as `setup` says, returning the PDF
        /// with the pages of one copy.
        ///
        /// Pages are numbered from `first_page_number`; the pages in the selection (by those
        /// numbers) are kept, and the file holds them once per copy. With `marks`, a copy is the
        /// kept pages once per mark, the mark at the top right of each.
        pub(super) fn finish_marked(
            mut self,
            setup: &PrintSetup,
            marks: &[CopyLabel],
        ) -> Result<PrintedDocument, PrintError> {
            setup.check()?;
            let kept = marked(self.numbered(setup)?, marks, self.right())?;
            let mut file: Vec<Sheet> = Vec::new();
            for _ in 0..setup.copies {
                file.extend(kept.iter().cloned());
            }
            let pdf = write_pdf(self.width, self.height, &file)?;
            let pages = kept
                .iter()
                .map(|sheet| sheet.layout(self.width, self.height))
                .collect();
            Ok(PrintedDocument {
                pdf,
                pages,
                copies: u32::from(setup.copies),
                marks: marks.to_vec(),
            })
        }

        /// As [`Canvas::finish_marked`], with each of `setup.copies` marked as the next of
        /// `labels`, so no two copies carry the same words; one past the last has no mark.
        pub(super) fn finish_copies(
            mut self,
            setup: &PrintSetup,
            labels: &[CopyLabel],
        ) -> Result<PrintedDocument, PrintError> {
            setup.check()?;
            let kept = self.numbered(setup)?;
            let count = usize::from(setup.copies);
            let marks: Vec<CopyLabel> = labels.iter().copied().take(count).collect();
            let mut file = marked(kept.clone(), &marks, self.right())?;
            for _ in marks.len()..count {
                file.extend(kept.iter().cloned());
            }
            let pdf = write_pdf(self.width, self.height, &file)?;
            Ok(PrintedDocument {
                pdf,
                pages: file
                    .iter()
                    .map(|sheet| sheet.layout(self.width, self.height))
                    .collect(),
                copies: 1,
                marks,
            })
        }

        /// The pages of the selection, each with its number.
        fn numbered(&mut self, setup: &PrintSetup) -> Result<Vec<Sheet>, PrintError> {
            self.end_page();
            let count = u32::try_from(self.done.len()).map_err(|_| too_large())?;
            let first = setup.first_page_number;
            let last = first.checked_add(count - 1).ok_or_else(too_large)?;
            let baseline = self.height.saturating_sub(MARGIN);
            let centre = self.width / 2;
            let mut kept: Vec<Sheet> = Vec::new();
            for (mut sheet, number) in std::mem::take(&mut self.done).into_iter().zip(first..) {
                if !setup.pages.contains(number) {
                    continue;
                }
                let label = format!("Page {number} of {last}");
                let x = centre.saturating_sub(text_width(&label, TABLE, false) / 2);
                push_text(&mut sheet.ops, x, baseline, TABLE, false, &label)?;
                kept.push(sheet);
            }
            if kept.is_empty() {
                return Err(setup_error(format!(
                    "the pages to print ({}) select no page: the document has pages {first} to {last}",
                    setup.pages.describe()
                )));
            }
            Ok(kept)
        }
    }

    /// `kept` once per mark, with the mark in the top margin of each page against `right`; `kept`
    /// as it is without marks.
    fn marked(kept: Vec<Sheet>, marks: &[CopyLabel], right: i32) -> Result<Vec<Sheet>, PrintError> {
        if marks.is_empty() {
            return Ok(kept);
        }
        let mut all = Vec::with_capacity(kept.len().saturating_mul(marks.len()));
        for mark in marks {
            let words = mark.words();
            let x = right.saturating_sub(text_width(words, TABLE, true));
            for sheet in &kept {
                let mut sheet = sheet.clone();
                push_text(&mut sheet.ops, x, MARK, TABLE, true, words)?;
                all.push(sheet);
            }
        }
        Ok(all)
    }

    /// One page of `width` by `height` points holding only `texts` (left edge, baseline, size,
    /// text), with no margin and no page number: a cheque.
    pub(super) fn free_page(
        width: i32,
        height: i32,
        texts: &[(i32, i32, i32, String)],
    ) -> Result<PrintedDocument, PrintError> {
        let mut ops = Vec::with_capacity(texts.len());
        for (x, baseline, size, text) in texts {
            push_text(&mut ops, *x, *baseline, *size, false, text)?;
        }
        let sheet = Sheet {
            ops,
            images: Vec::new(),
        };
        let pdf = write_pdf(width, height, std::slice::from_ref(&sheet))?;
        Ok(PrintedDocument {
            pdf,
            pages: vec![sheet.layout(width, height)],
            copies: 1,
            marks: Vec::new(),
        })
    }

    fn too_large() -> PrintError {
        PrintError::Render {
            reason: "the document has too many pages to number".to_owned(),
        }
    }

    /// Object numbers: 1 catalog, 2 page tree, 3 and 4 fonts, then a page and its content per page.
    fn page_refs(index: usize) -> Result<(Ref, Ref), PrintError> {
        let page = index
            .checked_mul(2)
            .and_then(|n| n.checked_add(5))
            .and_then(|n| i32::try_from(n).ok())
            .filter(|n| *n > 0 && *n < i32::MAX)
            .ok_or_else(too_large)?;
        Ok((Ref::new(page), Ref::new(page + 1)))
    }

    /// The resource name of the `index`th logo of a document.
    fn logo_name(index: usize) -> String {
        format!("L{index}")
    }

    /// The logos of `pages`, each once.
    fn logos(pages: &[Sheet]) -> Vec<&Logo> {
        let mut out: Vec<&Logo> = Vec::new();
        for image in pages.iter().flat_map(|p| &p.images) {
            if !out.contains(&&image.logo) {
                out.push(&image.logo);
            }
        }
        out
    }

    /// Embeds `logo` as object `id`: its pixels, compressed, in the file itself.
    fn embed_logo(pdf: &mut Pdf, id: Ref, logo: &Logo) -> Result<(), PrintError> {
        let side = |v: u32| i32::try_from(v).map_err(|_| too_large());
        let data = miniz_oxide::deflate::compress_to_vec_zlib(logo.rgb(), 6);
        let mut image = pdf.image_xobject(id, &data);
        image
            .width(side(logo.width())?)
            .height(side(logo.height())?)
            .bits_per_component(8);
        image.color_space().device_rgb();
        image.filter(Filter::FlateDecode);
        Ok(())
    }

    fn content_stream(
        height: i32,
        sheet: &Sheet,
        logos: &[&Logo],
        used: &mut BTreeSet<usize>,
    ) -> Result<Vec<u8>, PrintError> {
        let mut content = Content::new();
        for image in &sheet.images {
            let Some(at) = logos.iter().position(|l| **l == image.logo) else {
                continue;
            };
            let bottom = height.saturating_sub(image.y.saturating_add(image.h));
            content.save_state();
            content.transform([pt(image.w), 0.0, 0.0, pt(image.h), pt(image.x), pt(bottom)]);
            content.x_object(Name(logo_name(at).as_bytes()));
            content.restore_state();
        }
        for op in &sheet.ops {
            match op {
                Op::Text {
                    x,
                    baseline,
                    size,
                    bold,
                    text,
                } => {
                    let font: &[u8] = if *bold { b"F2" } else { b"F1" };
                    content.begin_text();
                    content.set_font(Name(font), pt(*size));
                    content.next_line(pt(*x), pt(height.saturating_sub(*baseline)));
                    if shaped::needed(text) {
                        shaped::draw(&mut content, *size, *bold, text, used)?;
                    } else {
                        content.show(Str(text.as_bytes()));
                    }
                    content.end_text();
                }
                Op::Rule { x1, x2, y } => {
                    let y = pt(height.saturating_sub(*y));
                    content.set_line_width(0.5);
                    content.move_to(pt(*x1), y);
                    content.line_to(pt(*x2), y);
                    content.stroke();
                }
                Op::Fill { x, y, w, h } => {
                    content.rect(
                        pt(*x),
                        pt(height.saturating_sub(y.saturating_add(*h))),
                        pt(*w),
                        pt(*h),
                    );
                    content.fill_nonzero();
                }
            }
        }
        Ok(content.finish().to_vec())
    }

    fn write_pdf(width: i32, height: i32, pages: &[Sheet]) -> Result<Vec<u8>, PrintError> {
        let catalog = Ref::new(1);
        let tree = Ref::new(2);
        let regular = Ref::new(3);
        let bold = Ref::new(4);
        let mut pdf = Pdf::new();
        pdf.catalog(catalog).pages(tree);
        pdf.type1_font(regular)
            .base_font(Name(b"Helvetica"))
            .encoding_predefined(Name(b"WinAnsiEncoding"));
        pdf.type1_font(bold)
            .base_font(Name(b"Helvetica-Bold"))
            .encoding_predefined(Name(b"WinAnsiEncoding"));
        let mut kids = Vec::with_capacity(pages.len());
        let mut used = BTreeSet::new();
        let logos = logos(pages);
        let streams = pages
            .iter()
            .map(|sheet| content_stream(height, sheet, &logos, &mut used))
            .collect::<Result<Vec<_>, _>>()?;
        // The logos are numbered after the last page's objects, and the embedded fonts after them.
        let first_logo = page_refs(pages.len())?.0.get();
        let logo_ref = |at: usize| {
            i32::try_from(at)
                .ok()
                .and_then(|at| first_logo.checked_add(at))
                .ok_or_else(too_large)
        };
        let embedded = logo_ref(logos.len())?;
        for (at, logo) in logos.iter().enumerate() {
            embed_logo(&mut pdf, Ref::new(logo_ref(at)?), logo)?;
        }
        for (index, data) in streams.iter().enumerate() {
            let (page_ref, content_ref) = page_refs(index)?;
            kids.push(page_ref);
            {
                let mut page = pdf.page(page_ref);
                page.parent(tree)
                    .media_box(Rect::new(0.0, 0.0, pt(width), pt(height)))
                    .contents(content_ref);
                let mut resources = page.resources();
                let mut fonts = resources.fonts();
                fonts.pair(Name(b"F1"), regular).pair(Name(b"F2"), bold);
                for (name, font) in shaped::resources(&used, embedded) {
                    fonts.pair(Name(name.as_bytes()), font);
                }
                drop(fonts);
                if !logos.is_empty() {
                    let mut images = resources.x_objects();
                    for at in 0..logos.len() {
                        let id = Ref::new(logo_ref(at)?);
                        images.pair(Name(logo_name(at).as_bytes()), id);
                    }
                }
            }
            pdf.stream(content_ref, data);
        }
        shaped::embed(&mut pdf, &used, embedded)?;
        let count = i32::try_from(kids.len()).map_err(|_| too_large())?;
        pdf.pages(tree).kids(kids).count(count);
        Ok(pdf.finish())
    }
}

mod advance_doc;
mod foot;
mod goods_doc;
mod stock_doc;

use ledgerly_bank::upi::upi_payload;
use ledgerly_core::{Paise, StateCode};
use ledgerly_model::{Books, StoredGst, Voucher};
use qrcode::{Color, QrCode};

use crate::copies::{self, CopyLabel, invoice_copies};
use crate::letterhead::Letterhead;
use crate::setup::{Paper, PrintSetup};
use crate::template::{Block, BlockBody, ItemColumn, PrintError, Slot, TaxColumn, Template};
pub use advance_doc::{AdvanceHead, AdvanceVoucher, render_advance_pages};
pub use data::{GroupTax, TaxGroup, ZeroRated};
use data::{Invoice, unsupported};
pub use goods_doc::render_goods_pages;
use page::{Align, BODY, Canvas, Column};
pub use page::{PageImage, PageItem, PageLayout, PrintedDocument};
pub use stock_doc::{LineTaxes, render_challan_pages, render_order_pages};

/// Size of one QR module in points.
const QR_MODULE: i32 = 3;

/// Where a `upi_qr` block sends the payment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpiPayee<'a> {
    /// The payee's UPI address, such as `shop@bank`.
    pub vpa: &'a str,
    /// The payee's name.
    pub name: &'a str,
}

/// Renders the voucher on the template and returns the PDF bytes.
///
/// A template with a `upi_qr` block is `Unsupported` here, because the books hold no UPI address;
/// [`render_invoice_with_upi`] takes one.
///
/// # Errors
///
/// [`PrintError::Unsupported`] for input the renderer does not handle (see the module docs) and
/// [`PrintError::Render`] when the voucher or the books lack something the template prints, or
/// when the invoice totals disagree with what is posted.
pub fn render_invoice(
    t: &Template,
    v: &Voucher,
    books: &Books,
    gst: &StoredGst,
) -> Result<Vec<u8>, PrintError> {
    render_invoice_with_upi(t, v, books, gst, None)
}

/// Like [`render_invoice`], with the pages as laid out: the PDF is the same bytes.
///
/// # Errors
///
/// As [`render_invoice`].
pub fn render_invoice_pages(
    t: &Template,
    v: &Voucher,
    books: &Books,
    gst: &StoredGst,
) -> Result<PrintedDocument, PrintError> {
    render_invoice_with_upi_pages(t, v, books, gst, None)
}

/// Like [`render_invoice`], with the payee a `upi_qr` block pays to.
///
/// # Errors
///
/// As [`render_invoice`]; a `upi_qr` block with `upi` of `None` is `Unsupported`.
pub fn render_invoice_with_upi(
    t: &Template,
    v: &Voucher,
    books: &Books,
    gst: &StoredGst,
    upi: Option<&UpiPayee<'_>>,
) -> Result<Vec<u8>, PrintError> {
    render_invoice_with_upi_pages(t, v, books, gst, upi).map(|doc| doc.pdf)
}

/// Like [`render_invoice_with_upi`], with the pages as laid out.
///
/// # Errors
///
/// As [`render_invoice_with_upi`].
pub fn render_invoice_with_upi_pages(
    t: &Template,
    v: &Voucher,
    books: &Books,
    gst: &StoredGst,
    upi: Option<&UpiPayee<'_>>,
) -> Result<PrintedDocument, PrintError> {
    render_invoice_pages_with(t, v, books, gst, upi, &PrintSetup::default())
}

/// Like [`render_invoice_with_upi_pages`], laid out and cut as `setup` says (its paper, when
/// set, replaces the template's page size).
///
/// # Errors
/// As [`render_invoice_with_upi_pages`], and [`PrintError::Setup`] as
/// [`render_report_pages_with`].
pub fn render_invoice_pages_with(
    t: &Template,
    v: &Voucher,
    books: &Books,
    gst: &StoredGst,
    upi: Option<&UpiPayee<'_>>,
    setup: &PrintSetup,
) -> Result<PrintedDocument, PrintError> {
    render_invoice_pages_grouped(t, v, books, gst, upi, setup, &[])
}

/// Like [`render_invoice_pages_with`], with the tax worked out by the engine for each HSN or SAC
/// code (`groups`). The tax table then has one row per group and the item table's rate column
/// reads each line's own rate. Groups are checked against the stored GST lines first; an
/// empty slice prints as [`render_invoice_pages_with`] does.
///
/// # Errors
/// As [`render_invoice_pages_with`]; `Unsupported` when the groups do not cover every item line
/// once or do not add up to the stored tax.
pub fn render_invoice_pages_grouped(
    t: &Template,
    v: &Voucher,
    books: &Books,
    gst: &StoredGst,
    upi: Option<&UpiPayee<'_>>,
    setup: &PrintSetup,
    groups: &[TaxGroup],
) -> Result<PrintedDocument, PrintError> {
    setup.check()?;
    let invoice = Invoice::new(books, v, gst, groups)?;
    let marks = invoice_marks(&invoice, books, v, setup)?;
    let (width_mm, height_mm) = setup
        .paper
        .map_or_else(|| t.page.millimetres(), Paper::millimetres);
    let mut canvas = Canvas::new(mm_to_points(width_mm), mm_to_points(height_mm));
    for block in &t.blocks {
        render_block(&mut canvas, &invoice, block, (upi, None))?;
        canvas.skip(8);
    }
    canvas.finish_marked(setup, &marks)
}

/// What the IRP and the e-way bill portal gave for an invoice, printed under its first block
/// (round s23): the IRN, Ack No. and Ack Date as the accounting product prints them, the e-way
/// bill number, and the signed QR code. The QR code encodes the signed JWT as given; it is
/// scaled so it fits a box of [`EDOC_QR_BOX`] points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EDocPrint<'a> {
    /// The IRN, Ack No. and Ack Date (as it is to be printed), when an IRN is active.
    pub irn: Option<(&'a str, u64, &'a str)>,
    /// The signed QR code; `None` for an IRN typed in without one.
    pub signed_qr: Option<&'a str>,
    /// The e-way bill number, when one is active.
    pub ewb_no: Option<u64>,
}

/// The largest side of the printed e-invoice QR code, in points.
pub const EDOC_QR_BOX: i32 = 200;

/// The address of delivery of an invoice, where it differs from the buyer's (CGST Rules, rule 46(e),
/// (f) and (o)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryAddress<'a> {
    /// The address as recorded.
    pub address: &'a str,
    /// Its State, printed with its code.
    pub state: StateCode,
}

impl DeliveryAddress<'_> {
    /// The address and its State as one paragraph.
    fn line(&self) -> String {
        format!(
            "Address of delivery: {}. State: {:02}-{}",
            self.address.trim().trim_end_matches('.'),
            self.state.get(),
            self.state.name()
        )
    }
}

/// The declaration of rule 46(s) of the CGST Rules, inserted by Notification No. 14/2022-Central Tax
/// of 5 July 2022 (<https://cbic-gst.gov.in/pdf/central-tax/NN-14-2022-English.pdf>, read
/// 2026-12-25): an invoice issued "other than in the manner so specified under the said sub-rule (4)
/// of rule 48, by the taxpayer having aggregate turnover in any preceding financial year from 2017-18
/// onwards more than the aggregate turnover as notified under the said sub-rule" carries it.
pub const RULE_46S_DECLARATION: &str = "I/We hereby declare that though our aggregate turnover in any \
     preceding financial year from 2017-18 onwards is more than the aggregate turnover notified under \
     sub-rule (4) of rule 48, we are not required to prepare an invoice in terms of the provisions of \
     the said sub-rule.";

/// What an invoice prints besides its template's blocks (round s23).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct InvoiceExtras<'a> {
    /// The payee of the UPI QR code. When the template has no `upi_qr` block, the code is
    /// printed after the last block.
    pub upi: Option<UpiPayee<'a>>,
    /// The e-invoice and e-way bill facts.
    pub edoc: Option<EDocPrint<'a>>,
    /// The company's own printed matter (round s110); `None` prints none.
    pub letterhead: Option<&'a Letterhead>,
    /// Set on an export or a supply to an SEZ, for the endorsement of rule 46.
    pub zero_rated: Option<ZeroRated<'a>>,
    /// Where the goods are delivered, when the voucher records it (round s111). It prints after the
    /// buyer's address, unless it is that address.
    pub delivery: Option<DeliveryAddress<'a>>,
    /// Prints rule 46(s)'s declaration on a tax invoice (round s111): the caller knows that the rule
    /// applies, or that the company chose to print it.
    pub declaration: bool,
    /// Marks the copies of a tax invoice when nothing was chosen: the first copy as the original,
    /// the second and the third with the rule's words for them. Not set for an e-invoice, which
    /// rule 48(6) takes out of the marks.
    pub mark_copies: bool,
}

/// Like [`render_invoice_pages_grouped`], with the [`InvoiceExtras`] printed.
///
/// # Errors
/// As [`render_invoice_pages_grouped`]; [`PrintError::Render`] when a QR code cannot be encoded.
pub fn render_invoice_pages_extras(
    t: &Template,
    v: &Voucher,
    books: &Books,
    gst: &StoredGst,
    extras: &InvoiceExtras<'_>,
    setup: &PrintSetup,
    groups: &[TaxGroup],
) -> Result<PrintedDocument, PrintError> {
    setup.check()?;
    let invoice = Invoice::new(books, v, gst, groups)?;
    let (width_mm, height_mm) = setup
        .paper
        .map_or_else(|| t.page.millimetres(), Paper::millimetres);
    let mut canvas = Canvas::new(mm_to_points(width_mm), mm_to_points(height_mm));
    let upi = extras.upi.as_ref();
    let foreign = if setup.base_and_foreign_total {
        invoice.foreign_total()?
    } else {
        None
    };
    let marks = invoice_marks(&invoice, books, v, setup)?;
    foot::logo(
        &mut canvas,
        extras.letterhead.and_then(|own| own.logo.as_ref()),
    );
    for (i, block) in t.blocks.iter().enumerate() {
        render_block(
            &mut canvas,
            &invoice,
            block,
            (upi, extras.zero_rated.as_ref()),
        )?;
        if let (BlockBody::Header { slots } | BlockBody::Details { slots }, Some(delivery)) =
            (&block.body, &extras.delivery)
            && slots.contains(&Slot::PartyAddress)
            && !invoice.is_party_address(delivery)?
        {
            canvas.paragraph(&delivery.line(), BODY, false)?;
        }
        if let (BlockBody::Totals { .. }, Some((label, value))) = (&block.body, &foreign) {
            canvas.label_value(label, value, BODY, true)?;
        }
        canvas.skip(8);
        if i == 0
            && let Some(edoc) = &extras.edoc
        {
            render_edoc(&mut canvas, edoc)?;
            canvas.skip(8);
        }
    }
    let has_upi_block = t.blocks.iter().any(|b| matches!(b.body, BlockBody::UpiQr));
    if let Some(payee) = upi
        && !has_upi_block
    {
        canvas.paragraph("Scan to pay with UPI", BODY, true)?;
        render_upi(&mut canvas, &invoice, Some(payee))?;
    }
    if extras.declaration && invoice.is_tax_invoice() {
        canvas.skip(8);
        canvas.paragraph(RULE_46S_DECLARATION, BODY, false)?;
    }
    if let Some(own) = extras.letterhead {
        if invoice.asks_payment() {
            foot::payment_and_terms(&mut canvas, own)?;
        }
        let (_, company) = invoice.slot(Slot::CompanyName)?;
        foot::signature(&mut canvas, &company, foot::signatory(own))?;
    }
    if extras.mark_copies && setup.copy_labels.is_none() && invoice.is_tax_invoice() {
        return canvas.finish_copies(setup, invoice_copies(books, v));
    }
    canvas.finish_marked(setup, &marks)
}

/// The copies to mark, as `setup` asks: only a tax invoice has them (rule 48; see
/// [`crate::copies`]), so a mark asked for on another document is refused.
fn invoice_marks(
    invoice: &Invoice<'_>,
    books: &Books,
    v: &Voucher,
    setup: &PrintSetup,
) -> Result<Vec<CopyLabel>, PrintError> {
    let allowed = if invoice.has_marked_copies() {
        invoice_copies(books, v)
    } else {
        &[]
    };
    copies::chosen(setup.copy_labels.as_deref().unwrap_or(&[]), allowed)
}

fn render_edoc(canvas: &mut Canvas, e: &EDocPrint<'_>) -> Result<(), PrintError> {
    if let Some((irn, ack_no, ack_date)) = e.irn {
        canvas.paragraph(&format!("IRN: {irn}"), BODY, false)?;
        canvas.paragraph(&format!("Ack No.: {ack_no}"), BODY, false)?;
        canvas.paragraph(&format!("Ack Date: {ack_date}"), BODY, false)?;
    }
    if let Some(n) = e.ewb_no {
        canvas.paragraph(&format!("e-Way Bill No.: {n}"), BODY, false)?;
    }
    let Some(qr) = e.signed_qr else {
        return Ok(());
    };
    let code = QrCode::new(qr.as_bytes()).map_err(|err| PrintError::Render {
        reason: format!("could not encode the e-invoice QR code: {err}"),
    })?;
    let side = code.width();
    let dark: Vec<bool> = code
        .into_colors()
        .into_iter()
        .map(|c| matches!(c, Color::Dark))
        .collect();
    let module = (EDOC_QR_BOX / i32::try_from(side.max(1)).unwrap_or(EDOC_QR_BOX)).max(1);
    canvas.modules(&dark, side, module)
}

/// Splits `text` into lines no wider than `max_width` points at `size` (regular face).
pub(crate) fn wrap_text(text: &str, max_width: i32, size: i32) -> Vec<String> {
    page::wrap(text, max_width, size, false)
}

/// The line height of text of `size`.
pub(crate) fn line_height(size: i32) -> i32 {
    page::leading(size)
}

/// One page holding only the given texts (see `page::free_page`).
pub(crate) fn free_page(
    width: i32,
    height: i32,
    texts: &[(i32, i32, i32, String)],
) -> Result<PrintedDocument, PrintError> {
    page::free_page(width, height, texts)
}

/// Millimetres to whole points (72 per 25.4 mm), rounded to the nearest point.
fn mm_to_points(mm: u16) -> i32 {
    (i32::from(mm) * 720 + 127) / 254
}

fn render_block(
    canvas: &mut Canvas,
    invoice: &Invoice<'_>,
    block: &Block,
    (upi, zero_rated): (Option<&UpiPayee<'_>>, Option<&ZeroRated<'_>>),
) -> Result<(), PrintError> {
    if invoice.is_bill_of_supply() && matches!(block.body, BlockBody::TaxTable { .. }) {
        return Ok(());
    }
    if let Some(title) = &block.title {
        canvas.paragraph(title, BODY, true)?;
    }
    match &block.body {
        BlockBody::Header { slots } | BlockBody::Details { slots } => {
            for slot in slots {
                render_slot(canvas, invoice, *slot)?;
            }
            if slots.contains(&Slot::DocumentTitle) {
                for statement in invoice.statements(zero_rated) {
                    canvas.paragraph(&statement, BODY, false)?;
                }
            }
            Ok(())
        }
        BlockBody::Totals { slots } => {
            for slot in slots {
                if *slot == Slot::TaxTotal && invoice.is_bill_of_supply() {
                    continue;
                }
                let (label, value) = invoice.slot(*slot)?;
                let bold = matches!(slot, Slot::GrandTotal);
                canvas.label_value(label, &value, BODY, bold)?;
                if *slot == Slot::TaxableTotal
                    && let Some(exempt) = invoice.exempt_value()?
                {
                    canvas.label_value("Exempt value", &exempt, BODY, false)?;
                }
            }
            Ok(())
        }
        BlockBody::ItemTable { columns } => {
            let shown = invoice.shown_item_columns(columns);
            let rows = invoice.item_rows(&shown)?;
            canvas.table(&item_columns(&shown), &rows)
        }
        BlockBody::TaxTable { columns } => {
            let shown = invoice.shown_tax_columns(columns);
            let rows = invoice.tax_table_rows(&shown)?;
            canvas.table(&tax_columns(&shown), &rows)
        }
        BlockBody::AmountInWords => canvas.paragraph(&invoice.words()?, BODY, false),
        BlockBody::UpiQr => render_upi(canvas, invoice, upi),
        BlockBody::Text { text } => canvas.paragraph(text, BODY, false),
    }
}

/// Prints one slot of a header or details block: the company name and the document title large,
/// everything else as `label: value`.
fn render_slot(canvas: &mut Canvas, invoice: &Invoice<'_>, slot: Slot) -> Result<(), PrintError> {
    if slot == Slot::PartyAddress && invoice.leaves_out_address()? {
        return render_party_state(canvas, invoice);
    }
    let (label, value) = invoice.slot(slot)?;
    let text = if label.is_empty() {
        value
    } else {
        format!("{label}: {value}")
    };
    match slot {
        Slot::CompanyName => canvas.paragraph(&text, 14, true),
        Slot::DocumentTitle => canvas.paragraph(&text, 16, true),
        Slot::CompanyAddress
        | Slot::CompanyGstin
        | Slot::VoucherNumber
        | Slot::VoucherDate
        | Slot::PartyName
        | Slot::PartyAddress
        | Slot::PartyGstin
        | Slot::PlaceOfSupply
        | Slot::TaxableTotal
        | Slot::TaxTotal
        | Slot::RoundOff
        | Slot::GrandTotal => canvas.paragraph(&text, BODY, false),
    }?;
    if slot == Slot::PartyAddress {
        render_party_state(canvas, invoice)?;
    }
    Ok(())
}

fn render_party_state(canvas: &mut Canvas, invoice: &Invoice<'_>) -> Result<(), PrintError> {
    match invoice.party_state()? {
        Some(state) => canvas.paragraph(&format!("State: {state}"), BODY, false),
        None => Ok(()),
    }
}

fn render_upi(
    canvas: &mut Canvas,
    invoice: &Invoice<'_>,
    upi: Option<&UpiPayee<'_>>,
) -> Result<(), PrintError> {
    let payee = upi.ok_or_else(|| {
        unsupported("a upi_qr block needs the payee's UPI address, which the books do not hold")
    })?;
    let grand: Paise = invoice.grand_total()?;
    let payload = upi_payload(payee.vpa, payee.name, grand, invoice.number().unwrap_or(""))
        .map_err(|e| PrintError::Render {
            reason: e.to_string(),
        })?;
    let code = QrCode::new(payload.as_bytes()).map_err(|e| PrintError::Render {
        reason: format!("could not encode the UPI QR code: {e}"),
    })?;
    let side = code.width();
    let dark: Vec<bool> = code
        .into_colors()
        .into_iter()
        .map(|c| matches!(c, Color::Dark))
        .collect();
    canvas.paragraph(&format!("Pay to: {}", payee.vpa), BODY, false)?;
    canvas.modules(&dark, side, QR_MODULE)
}

fn item_columns(cols: &[ItemColumn]) -> Vec<Column<'_>> {
    cols.iter()
        .map(|c| match c {
            ItemColumn::Serial => column("#", 4, Align::Left),
            ItemColumn::Description => column("Description", 24, Align::Left),
            ItemColumn::Hsn => column("HSN/SAC", 9, Align::Left),
            ItemColumn::Quantity if cols.contains(&ItemColumn::BilledQuantity) => {
                column("Actual qty", 7, Align::Right)
            }
            ItemColumn::Quantity => column("Qty", 7, Align::Right),
            ItemColumn::BilledQuantity => column("Billed qty", 7, Align::Right),
            ItemColumn::Unit => column("Unit", 5, Align::Left),
            ItemColumn::Rate => column("Rate", 10, Align::Right),
            ItemColumn::Discount => column("Disc", 6, Align::Right),
            ItemColumn::TaxableValue => column("Taxable value", 12, Align::Right),
            ItemColumn::TaxRate => column("GST", 6, Align::Right),
            ItemColumn::Amount => column("Amount", 12, Align::Right),
        })
        .collect()
}

fn tax_columns(cols: &[TaxColumn]) -> Vec<Column<'_>> {
    cols.iter()
        .map(|c| match c {
            TaxColumn::Hsn => column("HSN/SAC", 9, Align::Left),
            TaxColumn::TaxableValue => column("Taxable value", 12, Align::Right),
            TaxColumn::CgstRate => column("CGST rate", 7, Align::Right),
            TaxColumn::CgstAmount => column("CGST", 10, Align::Right),
            TaxColumn::SgstRate => column("SGST rate", 7, Align::Right),
            TaxColumn::SgstAmount => column("SGST", 10, Align::Right),
            TaxColumn::IgstRate => column("IGST rate", 7, Align::Right),
            TaxColumn::IgstAmount => column("IGST", 10, Align::Right),
            TaxColumn::CessAmount => column("Cess", 8, Align::Right),
            TaxColumn::TotalTax => column("Total tax", 11, Align::Right),
        })
        .collect()
}

fn column(title: &'static str, weight: i32, align: Align) -> Column<'static> {
    Column {
        title,
        weight,
        align,
    }
}

/// A report to print: the engine's column headings and cell text, as the engine returns them
/// (see `ledgerly_reports::report_text`). Nothing here is computed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportPage {
    /// The company's name, printed at the top.
    pub company: String,
    /// The report's title, such as "Balance Sheet".
    pub title: String,
    /// The period or date the report is for, as text.
    pub period: String,
    /// Column headings; the first is the label column.
    pub headings: Vec<String>,
    /// Rows: one cell per heading.
    pub rows: Vec<Vec<String>>,
    /// Notes printed under the table.
    pub notes: Vec<String>,
    /// How each column aligns. Empty means the label column on the left and every other column
    /// on the right; otherwise one entry per heading.
    pub aligns: Vec<ColumnAlign>,
    /// How each row is drawn. Empty means every row plain; otherwise one entry per row.
    pub styles: Vec<RowStyle>,
}

/// Which edge a report column's text sits against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnAlign {
    /// Against the left edge.
    Left,
    /// Against the right edge (figures).
    Right,
}

/// How a report row is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowStyle {
    /// An ordinary line.
    Plain,
    /// A section heading: bold.
    Band,
    /// A total: bold.
    Total,
}

/// The share of the text width each column of a report gets, in points. A right-aligned column
/// (figures) is as wide as its widest figure or heading, so a figure never breaks across lines;
/// the left-aligned columns share the rest, the first (the label) a third more than the others.
/// When the figures alone would take more than three quarters of the width, the old fixed shares
/// (label 4, left 3, right 2) are used instead.
fn report_weights(page: &ReportPage, width: i32) -> Vec<i32> {
    let right = |n: usize| match page.aligns.get(n).copied() {
        Some(ColumnAlign::Left) => false,
        None if n == 0 => false,
        Some(ColumnAlign::Right) | None => true,
    };
    let fixed: Vec<i32> = (0..page.headings.len())
        .map(|n| match (right(n), n) {
            (false, 0) => 4,
            (false, _) => 3,
            (true, _) => 2,
        })
        .collect();
    let natural: Vec<i32> = (0..page.headings.len())
        .map(|n| {
            if !right(n) {
                return 0;
            }
            let heading = page
                .headings
                .get(n)
                .map_or(0, |h| page::text_width(h, page::TABLE, true));
            page.rows
                .iter()
                .filter_map(|r| r.get(n))
                .map(|c| page::text_width(c, page::TABLE, true))
                .fold(heading, i32::max)
                .saturating_add(page::PAD.saturating_mul(2))
                .saturating_add(2)
        })
        .collect();
    let figures: i32 = natural.iter().fold(0_i32, |a, w| a.saturating_add(*w));
    if figures.saturating_mul(4) > width.saturating_mul(3) {
        return fixed;
    }
    let left_share: i32 = fixed
        .iter()
        .zip(&natural)
        .filter(|(_, w)| **w == 0)
        .fold(0_i32, |a, (f, _)| a.saturating_add(*f));
    let rest = width.saturating_sub(figures);
    fixed
        .iter()
        .zip(&natural)
        .map(|(f, w)| {
            if *w == 0 {
                (rest.saturating_mul(*f) / left_share.max(1)).max(1)
            } else {
                *w
            }
        })
        .collect()
}

/// Renders a report as an A4 PDF: the company, title and period, then the table, with the
/// heading repeated on each page and "Page n of N" at the foot.
///
/// # Errors
/// [`PrintError::Unsupported`] for a character no built-in font has, and [`PrintError::Render`] when a row does not have one cell per heading, so a
/// figure is never printed under the wrong heading.
pub fn render_report(page: &ReportPage) -> Result<Vec<u8>, PrintError> {
    render_report_pages(page).map(|doc| doc.pdf)
}

/// Like [`render_report`], with the pages as laid out: the PDF is the same bytes, and the pages
/// are what it was written from (the print preview draws them).
///
/// # Errors
/// As [`render_report`].
pub fn render_report_pages(page: &ReportPage) -> Result<PrintedDocument, PrintError> {
    render_report_pages_with(page, &PrintSetup::default())
}

/// Like [`render_report_pages`], laid out and cut as `setup` says: the paper, the number the
/// first page carries, the pages that print and the copies in the file.
///
/// # Errors
/// As [`render_report`], and [`PrintError::Setup`] when the copies, the first page number or the
/// page range cannot be used (a range that selects no page of the document is one).
pub fn render_report_pages_with(
    page: &ReportPage,
    setup: &PrintSetup,
) -> Result<PrintedDocument, PrintError> {
    report_pages(page, setup, |page, width| Ok(report_weights(page, width)))
}

/// Like [`render_report_pages_with`], for a report that can have any number of columns (a columnar
/// register, round s111): every column is at least as wide as its widest figure and its longest
/// word, so no figure breaks across lines, and a page too narrow for that is refused.
///
/// # Errors
/// As [`render_report_pages_with`]; [`PrintError::Unsupported`] when the columns do not fit.
pub fn render_wide_report_pages_with(
    page: &ReportPage,
    setup: &PrintSetup,
) -> Result<PrintedDocument, PrintError> {
    report_pages(page, setup, whole_widths)
}

/// The width of each column of `page`, in points: what its figures and words need, then the room
/// left over to the text columns in order, as far as their longest line, and the rest to the label.
fn whole_widths(page: &ReportPage, width: i32) -> Result<Vec<i32>, PrintError> {
    let padded = |w: i32| {
        let pad = page::PAD.saturating_mul(2);
        w.saturating_add(pad).saturating_add(2)
    };
    let mut widths = Vec::with_capacity(page.headings.len());
    let mut wanted = Vec::with_capacity(page.headings.len());
    for (n, heading) in page.headings.iter().enumerate() {
        let figures = page.aligns.get(n) == Some(&ColumnAlign::Right);
        let cells = || page.rows.iter().filter_map(|r| r.get(n));
        let line = cells()
            .map(|c| page::text_width(c, page::TABLE, true))
            .fold(0, i32::max);
        let word = cells()
            .map(|c| page::longest_word(c, true))
            .fold(page::longest_word(heading, true), i32::max);
        let need = padded(if figures { word.max(line) } else { word });
        widths.push(need);
        wanted.push(if figures {
            need
        } else {
            need.max(padded(line))
        });
    }
    let used = widths.iter().fold(0_i32, |a, w| a.saturating_add(*w));
    if used > width {
        return Err(PrintError::Unsupported {
            reason: format!(
                "its {} columns do not fit across the page with every figure whole; show fewer \
                 columns, or export the report to CSV or XLSX (Ctrl+E) instead",
                page.headings.len()
            ),
        });
    }
    let mut room = width.saturating_sub(used);
    for (have, want) in widths.iter_mut().zip(&wanted) {
        let more = want.saturating_sub(*have).clamp(0, room);
        *have = have.saturating_add(more);
        room = room.saturating_sub(more);
    }
    if let Some(label) = widths.first_mut() {
        *label = label.saturating_add(room);
    }
    Ok(widths)
}

fn report_pages(
    page: &ReportPage,
    setup: &PrintSetup,
    widths_of: impl Fn(&ReportPage, i32) -> Result<Vec<i32>, PrintError>,
) -> Result<PrintedDocument, PrintError> {
    let (w, h) = setup.paper.unwrap_or(Paper::A4).millimetres();
    let mut canvas = Canvas::new(mm_to_points(w), mm_to_points(h));
    canvas.paragraph(&page.company, BODY, true)?;
    canvas.paragraph(&page.title, BODY, true)?;
    canvas.paragraph(&page.period, BODY, false)?;
    canvas.skip(8);
    if !page.aligns.is_empty() && page.aligns.len() != page.headings.len() {
        return Err(PrintError::Render {
            reason: "the report has a different number of column alignments than headings"
                .to_owned(),
        });
    }
    let widths = widths_of(page, canvas.content_width())?;
    let columns: Vec<Column<'_>> = page
        .headings
        .iter()
        .enumerate()
        .map(|(n, heading)| {
            let explicit = page.aligns.get(n).copied();
            let align = match explicit {
                Some(ColumnAlign::Left) => Align::Left,
                None if n == 0 => Align::Left,
                Some(ColumnAlign::Right) | None => Align::Right,
            };
            Column {
                title: heading.as_str(),
                weight: widths.get(n).copied().unwrap_or(1),
                align,
            }
        })
        .collect();
    let bold: Vec<bool> = page
        .styles
        .iter()
        .map(|s| !matches!(s, RowStyle::Plain))
        .collect();
    canvas.table_styled(&columns, &page.rows, &bold)?;
    for note in &page.notes {
        canvas.skip(6);
        canvas.paragraph(&format!("Note: {note}"), BODY, false)?;
    }
    canvas.finish(setup)
}

/// One part of a letter, down the page (see [`crate::letter`]).
pub(crate) enum LetterPart<'a> {
    /// Wrapped text.
    Text {
        /// The text, one paragraph.
        text: &'a str,
        /// Bold face.
        bold: bool,
    },
    /// Empty space, in points.
    Gap(i32),
    /// The next points stay on one page: a new page starts when they do not fit.
    Keep(i32),
    /// A table.
    Table {
        /// The column headings.
        headings: &'a [String],
        /// The width of each column, in points.
        widths: &'a [i32],
        /// Whether each column sits against the right edge.
        right: &'a [bool],
        /// The rows.
        rows: &'a [Vec<String>],
        /// Whether each row prints bold.
        bold: &'a [bool],
    },
}

/// The page a letter is laid out on, empty.
fn letter_canvas() -> Canvas {
    let (w, h) = Paper::A4.millimetres();
    Canvas::new(mm_to_points(w), mm_to_points(h))
}

/// The width between a letter's margins, in points.
pub(crate) fn letter_width() -> i32 {
    letter_canvas().content_width()
}

/// The height of a line of a letter's text, in points.
pub(crate) fn letter_line_height() -> i32 {
    page::leading(BODY)
}

/// The width a table column needs to hold `text` on one line, padding included.
pub(crate) fn letter_table_width(text: &str) -> i32 {
    page::text_width(text, page::TABLE, true)
        .saturating_add(page::PAD.saturating_mul(2))
        .saturating_add(2)
}

/// Lays out and writes `parts`, one under the other.
pub(crate) fn render_parts(parts: &[LetterPart<'_>]) -> Result<PrintedDocument, PrintError> {
    let mut canvas = letter_canvas();
    for part in parts {
        match part {
            LetterPart::Text { text, bold } => canvas.paragraph(text, BODY, *bold)?,
            LetterPart::Gap(points) => canvas.skip(*points),
            LetterPart::Keep(points) => {
                canvas.ensure(*points);
            }
            LetterPart::Table {
                headings,
                widths,
                right,
                rows,
                bold,
            } => {
                let columns: Vec<Column<'_>> = headings
                    .iter()
                    .zip(*widths)
                    .zip(*right)
                    .map(|((title, weight), right)| Column {
                        title: title.as_str(),
                        weight: *weight,
                        align: if *right { Align::Right } else { Align::Left },
                    })
                    .collect();
                canvas.table_styled(&columns, rows, bold)?;
            }
        }
    }
    canvas.finish(&PrintSetup::default())
}
