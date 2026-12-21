# Several GSTINs in one company (round s110)

A company may hold one GST registration in each State (and more than one in a State). The model
has always had `Company::registrations` as a list. No voucher said which of them it belongs to,
so every return refused such a company. This design records the registration on the voucher and
says what each reader of the company's GSTIN or State does with it.

## The law it rests on

Read 2026-12-21, from the official texts:

- CGST Act s.25(4): a person with more than one registration is, "in respect of each such
  registration, ... treated as distinct persons"
  (<https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf>). So returns, tax liability and
  credit are kept apart for each registration.
- CGST Rules, Rule 46(b): the invoice carries "a consecutive serial number ... unique for a
  financial year"; Rule 53(1)(d) says the same for credit and debit notes, and Rule 55(1) has
  delivery challans "serially numbered ... in one or multiple series" (<https://cbic-gst.gov.in/pdf/01062021-CGST-Rules-2017-Part-A-Rules.pdf>).
  As each registration is a distinct person, the number is unique within a registration and year:
  two registrations may each have an invoice 1.
- Schedule I para 2: a supply between distinct persons is a supply even without consideration.
  Goods or services moved between the company's own registrations are out of scope here and are
  refused by name.

## One function

`ledgerly_model::voucher_registration::registration_for(company, voucher)` returns the
registration of a voucher. Nothing else decides it.

| Recorded on the voucher | Company holds | Result |
| --- | --- | --- |
| a GSTIN the company holds | any | that registration |
| a GSTIN the company does not hold | any | refused, naming voucher and GSTIN |
| nothing | exactly one | the only one |
| nothing | several | refused, naming the voucher. Never deduced from date, State or party |
| nothing | none | refused: not registered |

The registration type on a date (`composition_on`, `type_over`) and the cancellation history, filing
dates and answers (`return_facts(gstin)`) are read on the registration that this function returns;
they are not decided here.

**Where it is stored**: `RareFields::gst_registration: Option<Gstin>`, left out of the stored form
while `None`, so old files load unchanged and are written unchanged.

**A company with one GSTIN stores nothing.** "None recorded" reads as the only registration. The
stored form, the memory of a large book and every figure of such a company stay exactly as they
were, and a mistyped GSTIN can still be corrected. When a second GSTIN is added, the vouchers
without one must be recorded by the user before the returns can be made: adding a registration does
not decide the past. The bulk record command is the user's own statement of it.

## The view of one registration

`ledgerly_gst::registration::registration_books(books, gstin)` gives the books one registration
sees. For a company with at most one GSTIN it is the books themselves, borrowed. Otherwise it is a
copy whose company holds only that registration (and its State) and whose vouchers are:

- those that belong to the registration, and
- those that carry no GST (ordinary payments, receipts, journals), which every registration sees,
  because Rule 37 needs the payments of a bill.

A voucher **needs** a registration when it is a sale, purchase, credit note, debit note or delivery
note; when a line posts to a GST tax ledger; when it carries an ITC adjustment mark; or when it is
an advance receipt carrying GST details. Optional vouchers are not in the books and need none.

The view is refused, by name, when:

1. a voucher needs a registration and none is recorded, on any date (Rule 37, notes and annual
   figures read other periods, so a period alone cannot be trusted);
2. one bill of one party is used by GST vouchers of two registrations: which registration its
   payments belong to cannot be told;
3. a voucher's party holds one of the company's own GSTINs (Schedule I para 2).

Existing builders then run on the view with no change in their rules. Because the view holds only
one registration's vouchers, its credit pool is its own.

A stock journal or godown transfer between two States is also a supply between distinct persons. A
godown holds no address and no State, so the books never show that two godowns are in different
States, and no return is refused on that ground. `ledgerly_gst::own_transfers` lists the stock
journals of a period instead: the GSTR-1 and GSTR-3B screens, and `export gstr1`, `gstr3b` and
`gstr9`, name each of them with its godowns and say that they are not checked. When a godown is
given a State, two different ones are to be refused there.

## Every reader of the single GSTIN or State

"Scoped" means it reads the view above (or `registration_for`). "Refuses" means a company with
several GSTINs is refused by name, as before.

### Engine

| Reader | What it does |
| --- | --- |
| `numbering.rs` (`next_number*`, `NumberIndex`, renumbering, insertion) | Sales, credit note, debit note and delivery note numbers are kept per registration. A number with none recorded counts against every registration |
| `vouchers.rs` `check_unique` | The same number may be used by two registrations |
| `vouchers.rs` post and alter | A recorded GSTIN must be held; it is not dropped by an alteration |

### GST crate

| Reader | What it does |
| --- | --- |
| `compute.rs` `bill_of_supply_scope`, `check_scope`, `company_supplier_state`, `party_supplier_state` | Scoped: the registration's own State decides intra- or inter-State |
| `itc.rs` `composition_on`, `rcm.rs` `recipient_ok` | Scoped to the voucher |
| `gstr1.rs`, `gstr1/ecommerce.rs`, `gstr1a.rs` | Scoped |
| `gstr3b.rs` `build_gstr3b_with_cycle`, `check_registration`, `received_in_other_state` | Scoped |
| `unpaid_bills.rs`, `rule37_period.rs`, `itc_adjustment.rs`, `advance_book.rs` | Scoped |
| `gstr9.rs`, `recon2b.rs` | Scoped |
| `composition.rs` `build_cmp08` | Refuses |
| `gstr1/filed.rs`, `gstr1_amend.rs` | A filed copy is of one GSTIN; the view is applied once, before it is compared |
| `own_transfers.rs` | Lists the stock journals a return of several GSTINs does not check |
| `rule42_report.rs` | Refuses: the marks are kept for a period, not for a GSTIN |
| `rcm_documents.rs` | Refuses |

### API, print, application, others

| Reader | What it does |
| --- | --- |
| `gst.rs`, `gstr1_table13.rs`, `gstr9.rs`, `unpaid_bills.rs`, `recon.rs` | Scoped through the GST crate |
| `registration.rs` | New: adds a registration, counts and records old vouchers over a date range, and refuses at entry a supply between own registrations or a GSTIN not yet in force while another is. Recording refuses, by name, vouchers with the tax of another GSTIN, from before the GSTIN took effect, or filed or given an IRN or e-way bill under another; those whose tax is no GSTIN's are recorded and named |
| `return_against.rs`, `stock/src/over_return.rs` | A note is set against the invoice of its own GSTIN |
| `bank_voucher.rs` | A payment or receipt on a GST ledger is refused, as a bank line cannot say whose it is |
| `sheet_import.rs`, `tally_file_import.rs`, `tally_import.rs` | Say how many vouchers they left with no GSTIN |
| `gst_filing.rs` | The monthly or quarterly choice is made for each GSTIN; for several GSTINs it is not assumed from the company's |
| `gstr3b_payment.rs`, `gstr3b_answers.rs` | Already keyed by GSTIN |
| `rcm_journal.rs`, `rcm_issued.rs`, `rule42.rs` | Refuse, or show nothing, for several |
| `nudges.rs` | Adds up every regular GSTIN |
| `msme.rs` `year_end` | A bill's credit is read in the view and with the facts of its own GSTIN; a bill whose GSTIN is not recorded refuses by name |
| `itc_draft.rs`, `registration_change.rs`, `return_facts.rs` | The voucher's own GSTIN, or the one asked for |
| `books_changed.rs` | Recording a GSTIN on a voucher changes figures |
| `insert_voucher.rs` | A filed period holds a voucher for the longest return period of any registration |
| `itc_adjustment.rs` | A reclaim is checked against the reversals of its own registration; the room and the drafted journal refuse for several |
| `voucher_gst.rs`, `command.rs`, `facade.rs` | Scoped to the voucher |
| `einvoice.rs`, `eway_note.rs` | Used to take the latest registration, a guess. Now the voucher's own, and only when it is the company's first: one address is kept, the first's, and the document must show the issuer's (Rule 46(a)). Any other refuses |
| `tds/statement.rs` | Used to take the latest registration. Left blank for several |
| `company_details.rs` | Refuses to remove a GSTIN that a voucher records |
| `print/src/pdf.rs` `registration` | As `einvoice.rs`: the first registration's documents only |
| `assist/src/validate.rs` | Unchanged: a drafted voucher records none, so a check that needs the company's State refuses when the registrations' States differ |
| `print/src/pdf/stock_doc.rs` | A challan of any GSTIN but the first refuses; an order shows the GSTIN recorded, or none |
| `tally-bridge` | A voucher's `CMPGSTIN` (<https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-12-21) is recorded when it is one of several the company holds. Another GSTIN is kept as a tag and counted in a warning. A repeated import keeps what the user recorded, and a tag kept from before the company held its one GSTIN. A voucher without the tag records none |
| application: `item_invoice`, `voucher_entry`, `stock_note` | Offer the choice when there are several, with none filled in (`screens/gstin_choice.rs`) |
| application: `shell/submit.rs`, `save_gate.rs` | A GST voucher with no GSTIN is not saved from any screen |
| application: `navigate.rs`, `gst.rs`, `unpaid_bills.rs` | The GST screen lists the GSTINs and shows one at a time; refuses when one of several is composition |
| application: `cmp08.rs`, `stat_card.rs`, `recent.rs` | Refuse, or show nothing, for several |
| application: `setup/details.rs` | Edits the first registration; it cannot be cleared while there are others, and saving keeps one added meanwhile |
| application: `setup/registrations.rs` | GSTINs of the company, opened from the company details (F11) or the palette: lists them, adds one, removes one added by mistake that nothing names (after a question), and counts then records the vouchers with none |
| CLI | `gstin list`, `add`, `remove`, `unrecorded` and `record`; `--gstin` on `stock note` |

What a round leaves unbuilt of these tables stays refused; the report of the round and
`design/PARITY-GAPS.md` say which.
