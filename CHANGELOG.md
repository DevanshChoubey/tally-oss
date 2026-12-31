# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Check after upgrading

- (round s111) A stock journal between godowns of two GSTINs, once the godowns say so, holds back
  the returns of the GSTIN the goods left. Enter a tax invoice in its place.
- **TDS and TCS statement files** (round s111): the Form 26Q and 27EQ files carried a deductee code,
  a reference number and a residence value that the official validation utility rejects. Write the
  file again if the utility refused one.
- **TDS and TCS outstanding on a past day** (round s111): the list left out tax that was paid after
  the day. If you used it for a year end, look at it again.
- **Imported stock** (round s111): in books made from an XML file or a pull, an invoice against a
  delivery or receipt note moved the goods a second time, and so did a credit note beside a
  Rejections In under the same tracking number. Closing stock and profit can be wrong: compare
  stock with the other program. Pull again, or import the file again with overwrite.
- **Rule 42 reversal** (round s111): with sales through an e-commerce operator that pays the tax
  under section 9(5) and exempt sales, too much credit was shown for reversal. Check months already
  reversed.
- **ESI of the lowest paid** (round s111): pay of up to Rs 176 a day was exempt from the employee's
  share in June to November 2026. No official text read settles that for those months, so they are
  refused now. Look at what you posted for such employees.
- (round s111) A taxable sale, credit note or customer debit note saved with no tax line holds back
  GSTR-1 and GSTR-3B of its month, by name, and so the year's GSTR-9 and Rule 42 working. Before,
  the returns showed the tax worked out from the item although the books held none: a sale of
  1,000.00 at 18% with no tax line was counted with 90.00 + 90.00. Open it and save it with its tax;
  a bill from before the books begin goes in the opening bills instead, and a commercial credit note
  in a journal. A sale whose tax was posted to a ledger that is not marked as a GST tax ledger is
  named too: mark the ledger. (CGST Act s.31, Rule 46(l) and (m).)
- (round s111) If you record your GSTR-1 as filed (`ledgerly gstr1-filed record`): GSTR-3B now takes
  the tax of documents entered or corrected after that, once. It adds only what the GSTR-3B of the
  document's own month did not have on the day it was filed. An invoice of 20 October entered on 25
  November, after October's GSTR-3B of 20 November, adds its tax to November; entered on 15 November
  it adds nothing, as October's GSTR-3B had it. (CGST Act s.37(3): tax is paid "in case there is a
  short payment".) Do not add such tax by hand any more, as version 1.1.0 asked.
- (round s111) In that case GSTR-3B, and "GST cash payable" on Home, are refused by name until you
  mark GSTR-3B of the document's month as filed (GST screen, with its day), and record each GSTR-1
  between.
- (round s111) A GSTR-1 recorded by version 1.1.0 does not say whether an invoice left out earlier
  was added to it by hand. If your books have such an invoice, the next GSTR-1 names it, and GSTR-3B
  is refused if its tax is still to be paid. Withdraw that record and record the return again.
- (round s111) Credit notes on exempt, nil-rated or non-GST goods come off GSTR-3B 3.1(c) and
  3.1(e). Before, such a note refused the return. Exempt sales of 10,000.00 less a note of 2,000.00:
  8,000.00. GSTR-1 names the note with what to enter on the portal, shows Table 8 before it, and
  refuses the JSON file of that month, as before; GSTR-9 has it in row 5H.
- (round s111) Exempt or nil-rated goods sold abroad or to an SEZ are in Table 6A or 6B and in
  3.1(b), without tax and without an LUT choice. Before, they were held back. (IGST Act s.16(1) and
  (2).)
- (round s111) A month whose credit notes are more than its sales now has figures with a minus sign:
  GSTR-1 Table 7 in any month, and GSTR-3B 3.1(a) and 3.1(b) (3.1(c), 3.1(e) and 3.1.1(ii) too) from
  September 2024. Before, they were held back. The JSON file and the payment of tax stay refused.
  The next month's payment does not take the negative liability the portal carries over; look it up
  in the Negative Liability Statement.
- (round s111) An invoice filed in GSTR-1 to the wrong customer is listed for Table 9A; before, it
  was named as one the portal does not take.
- (round s111) Only if you say in the godown form that a godown is in a State where the company has
  no GSTIN: a stock journal to or from it is refused, and one saved before holds back the returns of
  its month.
- (round s111) A purchase from your own PAN under another GSTIN that owes nobody, its value credited
  to a branch or capital account, is taken as paid for the 180-day rule. Before, the rule was
  refused for it. A purchase with a price, owed to the supplier, is worked out as in 1.1.0. (Rule
  37(1), first proviso: supplies "made without consideration as specified in Schedule I".)
- (round s111) The 180-day rule works out bills it used to refuse, so GSTR-3B 4(B)(2) can show a
  figure where it showed a reason: a purchase paid on account or from a supplier not kept bill by
  bill, when nothing was left to pay that supplier on some day of the 180, is paid; a debit note
  with GST set against a bill lowers its value and its credit. (Rule 37(1); CGST Act s.34(1).)
- (round s111) An advance refunded in a later month no longer holds back GSTR-1 and GSTR-3B: it is
  in no table, and its tax is claimed in FORM GST RFD-01.
- (round s111) Credit and debit notes to a UIN holder are in GSTR-1 Table 9B and in GSTR-3B; before,
  they were held back.

### Added

- **A supplier's bill to a purchase voucher** (round s112; built, and not in this release: every
  assistant feature stays off). A PNG or JPEG photo or a PDF of a bill is read into a draft, chosen in
  the file dialog, dropped on the screen or given by its path. The draft becomes the voucher the
  purchase form would make, with ledgers or with stock items, for a supplier in the company's State or
  another. What the bill does not say is asked and never guessed: the place of supply, the company's
  GSTIN, reverse charge and its date of supply, the stock item, its unit. A printed value, tax, total
  or round-off that differs from the engine's stops the draft with both figures shown. The bill opens
  one New Ref named by the supplier's invoice number, with the credit period of the ledger; GSTR-2B
  finds the purchase by that number and date. The same supplier and invoice number in the same year is
  held until the person says it is another bill, and a file read before says where its draft or
  voucher is. "Open in the purchase form" takes everything read there to be finished. The file is
  not kept with the voucher. On the review card Space confirms one value for each press, also when held
  down, and Enter opens the purchase form and confirms nothing.
- (round s112) Each assistant feature has a release switch of its own, so that bill reading can be
  turned on while plain-words entry, Ask your books, bank suggestions and 2B explanations stay hidden.
- (round s111) A company with several GSTINs keeps the address of each one after the first, entered
  with the GSTIN or later on the screen GSTINs of the company (Alt+S) or with `ledgerly gstin add
  --address ... --pincode ...` and `ledgerly gstin address`. Invoices, notes, delivery challans,
  e-invoices and e-way bills show the address, State code and PIN code of the GSTIN on the voucher.
- (round s111) A GSTIN added by mistake is removed with Alt+D on the GSTINs screen. One that a
  voucher, a filed return or another record names stays, with the reason.
- (round s111) `ledgerly edoc ... --gstin` says which GSTIN's document is meant when two have the
  same number. The IRP's bulk result is matched by its "Seller GSTIN".
- (round s111) A company with several GSTINs: the reverse-charge journal, its payment, the
  self-invoice and the payment voucher are each GSTIN's own. The journal and payment cards use the
  GSTIN chosen on the voucher, and the documents show that GSTIN's address and follow its own
  numbers.
- (round s111) A payment or receipt on a GST ledger can be made from a bank line in such a company:
  the dialog asks which GSTIN it belongs to, for one line and for several.
- (round s111) An invoice from one of your GSTINs to another is worked out: outward tax of the one,
  credit of the other once it records the invoice. The invoice asks what its value rests on (CGST
  rule 28).
- (round s111) The Rule 42 working, the credit marked for it, and the input credit journal are each
  GSTIN's own.
- (round s111) CMP-08 is made for each GSTIN when all of them are on composition, each with its own
  category. A composition GSTIN beside a regular one on the same PAN is refused, with the reason
  (CGST Act s.10(2)).
- (round s111) A godown can say which GSTIN of the company its stock is under, that it is in a State
  where the company has no GSTIN, or that it is a third party's place (godown form, English and
  Hindi; `ledgerly godown list` and `ledgerly godown set`). Company files without it open unchanged.
- (round s111) Exempt and nil-rated goods exported or sent to an SEZ are reported as zero-rated
  without payment of tax (GSTR-1 Tables 6A and 6B, GSTR-3B 3.1(b)); no LUT choice is asked for them.
- (round s111) An invoice left out of a filed GSTR-1 is listed for its ordinary table of a later
  return, and an invoice filed to the wrong recipient is amended in Table 9A.
- (round s111) `ledgerly export gstr1a`: the GSTR-1A of a period, from its GSTR-1 recorded as filed.
- **e-Invoice: Exported section** (round s111): an invoice exported for IRN generation moves from
  Pending to Exported until its IRN is recorded, and back to Pending if its e-invoice changes.
  `ledgerly edoc export` writes the bulk files; `edoc einvoice --out FILE --record` records a single
  one. Exporting now needs the right to create GST return records.
- **Customer debit notes on exports, SEZ supplies and deemed exports** (round s111) are placed in
  GSTR-1 and GSTR-3B and have an e-invoice.
- **Port code list** (round s111): an export's port can be picked by code or name; a typed code still
  works.
- **GST receipt and refund vouchers** (round s111): a receipt that takes an advance prints as a
  receipt voucher (rule 50) and a payment set against it as a refund voucher (rule 51). Choose it in
  the print card or with `print-voucher --advance-voucher`. A missing particular is named; enter it
  with Alt+J on the receipt.
- **Rule 46(s) declaration** (round s111): printed on tax invoices that e-invoicing does not cover
  once its date is set, or on every tax invoice that is not an e-invoice if the company chooses.
- **More vouchers print** (round s111): receipt notes, rejections in and out, stock and manufacturing
  journals and physical stock.
- **Tracking No. and Order No. on one line** (round s111): an invoice line can carry both; the order
  counts the goods once.
- **Bill part of a note** (round s111): an invoice can bill a delivery or receipt note and other
  goods: clear a line's tick to take it off the tracking number.
- **Rate and quantity from an order** (round s111): picking an order on a delivery or receipt note
  fills its rate, and its quantity when nothing of it has moved yet.
- **Value of a pending order** (round s111): the order outstandings show the rate and value of the
  selected row, when the value is exact to the paisa.
- **Physical counts** (round s111): a count can share a date with sales and purchases entered before
  it, and can be above the book for items at last purchase cost or standard cost.
- **Moving in with stock** (round s111): the import brings in quantities in two units,
  alternate units, batch manufacturing and expiry dates, price lists, standard rates, a party's price
  level and stock journals. A quantity or rate that is not exact is reported, never rounded.
- **Prices on importing again** (round s111): prices entered here stay. New lists and dates are
  added, and each difference is named.
- **Stock journals** (round s111) come in from a workbook with a Side column (Consumption or
  Production), and go out in the XML export, with batches and prices.
- **Batches** (round s111): the expiry can be typed as "3 months" after the Mfg date. A sale or
  delivery note from a batch past its recorded expiry says the date and is not blocked.
- **TDS on rent from 1 April 2025** (round s111; section 194-I), with its Form 26Q codes.
- **TDS from the bank statement** (round s111): a payment that tax was taken off can be made from its
  bank statement line.
- **TDS and TCS on imported vouchers** (round s111): the tax can be worked out and stored where it
  agrees with the file; the others are named and left as they are.
- **Statement rows with no tax** (round s111): sums within the limit can be given in Forms 26Q and
  140; goods under a buyer's declaration and nil certificates are given in Forms 27EQ and 143.
- **Form 138 (24Q) for Government offices** (round s111): quarters 1 to 3, for Central and State
  Government offices, by challan or book entry.
- **Salary tax** (round s111): the employee form takes previous employers' salary and tax and, for the
  regular tax regime, the rent paid and the year's deductions and house property loss. The monthly
  tax and Form 16 count them within the Act's limits. A pay head can be house rent allowance, or
  travel and conveyance spent on duty (not taxed), and tax on a bonus can be deducted in the month it
  is paid.
- **Payroll process tab** (round s111): a voucher date and a narration.
- A party's credit limit, overdue check and MSME details can be entered on the ledger form itself,
  on create and alter, under More details. The ledger and these facts are saved together or not at
  all (round s111).
- A party ledger can count post-dated receipts against its credit limit before their date. It is off
  unless you turn it on (round s111).
- New report: MSME Interest on Late Payment (MSMED Act, 2006, section 16), for the whole months a
  micro or small supplier was paid late, at three times the bank rate you enter on the new MSME bank
  rates screen or with `ledgerly msme bank-rate` (round s111).
- New report: MSME Deductions on Payment: what an earlier year could not deduct under section 43B(h)
  and the chosen year can, because it was paid in it (round s111).
- Bills receivable and payable can be aged from the bill date: F6 (Ageing method) on the screen,
  `export outstandings --by-bill-date` in the CLI. Ageing by due date stays the start (round s111).
- Cash/Bank Book: every cash, bank and bank overdraft ledger with its opening balance, debits,
  credits and closing balance; Enter on a ledger opens its Ledger Monthly Summary. In the palette
  and as `export analysis cash-bank-book` (round s111).
- A register's vouchers have a columnar view (F8: the ledgers in columns, with the party's address,
  GSTIN, PAN, order numbers, reference and narration as choices) and an extract (Alt+F8: debits and
  credits by group, Alt+F1 for the ledgers) (round s111).
- Registers print and export as PDF, in each of these layouts. A register too wide for the page is
  refused rather than printed with a broken figure (round s111).
- Registers for payments, receipts, contras, journals, credit notes, debit notes, memorandums and
  reversing journals open from the palette (round s111).
- Scenarios: name a set of voucher types and see the trial balance, balance sheet, profit and loss,
  a group, a ledger, the cash and bank book or a budget report with their memorandum, reversing
  journal and optional vouchers added (Scenarios in the palette, Alt+S on a report) (round s111).
- Auto Column has Half Yearly and Yearly (round s111).
- State the part of a loan or other balance that stands under another head on a balance sheet date,
  such as the part due within twelve months (round s111).
- Cost centre classes: a named set of percentages splits a voucher line between cost centres, by a
  button or by typing the class name in the line's cost centres; also `ledgerly cost-class`. The
  percentages of each cost category must come to 100, and a split that is not whole paise is refused
  (round s111).
- Cash Flow Projection: the bank balance expected for each month left of the financial year, from
  the bills falling due, with or without the cash account and the overdue bills; also `ledgerly
  export analysis cash-flow-projection` (round s111).
- Interest calculation: a ledger can bear interest on its balance or on each bill, at one or more
  rates (30-day month, calendar month, 365-day year, calendar year), from a date or from a number of
  days after the due date. The user chooses which balances bear it, whether an invoice's and a
  receipt's own day count, and the rounding. Screen "Interest calculation"; `ledgerly interest
  list|set|remove` (round s111).
- Reports "Interest receivable and payable" (every ledger with interest settings) and "Ledger
  interest" (each stretch of days with its balance, rate and interest); `ledgerly export analysis
  interest` and `ledger-interest --ledger` (round s111).
- The Trial Balance, Balance Sheet and Profit & Loss A/c can be shown in a foreign currency at a
  rate the user types; the rate is printed on the report. Palette "Statement in a foreign currency";
  `ledgerly export analysis trial-balance-in-currency` (also `balance-sheet-in-currency`,
  `profit-and-loss-in-currency`) with `--currency` and `--rate` (round s111).
- Receivables and payables in a foreign currency now list amounts kept on account, by the currency
  they were entered in, instead of refusing the report (round s111).
- A payment, receipt or journal line in a foreign currency that settles several bills can be given
  its rupee value, `$1205.68 @ 74.16 = 89413.22`, when the bills' rounded values come to a paisa
  more or less (round s111).
- **Address of delivery** (round s111): a sale can record one in More details and it prints on the
  invoice. With the name, place, PIN code and GSTIN (or URP) entered, the e-invoice JSON carries it as
  the ship-to details, also with Part B; without them the e-invoice is refused and the missing one
  named. The separate e-way bill JSON is refused for such a sale or delivery note.
- **Imported consignee and dispatch details** (round s111): an e-invoice or e-way bill JSON is refused,
  naming the detail, when an imported voucher gives another place than the buyer's or the company's.
- **Debit note after a rejection out** (round s111): it can carry the receipt note's tracking number
  and moves no stock. The rejection out, bill or receipt note it rests on can no longer be changed,
  cancelled or deleted from under it.
- **Stock value with goods returned to suppliers** (round s111): it is shown whenever every reading
  of where the goods came from gives one figure, worked out exactly over any number of purchases
  (before: at most 2,500 combinations). Goods bought and returned at one price, and goods all sold
  since, are valued however many returns there are.
- **Debit notes with an amount only** (round s111): under FIFO and last purchase cost they no longer
  hide the item's value when the goods they can be for are all sold, or a later purchase sets the
  rate.
- **Godown and batch summaries** (round s111): an item that cannot be valued no longer stops the
  report; its values and the totals that include it say why.
- **Actual and billed quantity** (round s111): an item line can be billed for another quantity than was
  supplied (free goods, a short bill). The stock moves by the actual quantity and the rate is for the
  billed one. Turn the two columns on in the company's features. The import brings in both, prints
  show both, and the e-invoice gives the free quantity. GSTR-1's HSN summary and the e-way bill refuse
  such a line by name, since no official source says which quantity they take.
- **Debit notes with items in the import** (round s111): a purchase return with stock lines comes in
  from a file and from the live pull. Goods on a sales ledger are still refused.
- **Closing stock value in the check** (round s111): after a live pull, each item's closing value is
  compared with the other program's when its answer has one. A year whose answer has none is named.
- **Credit periods on opening bills** (round s111): type weeks, months or years, such as 2 w, 3 m or
  1 y.
- **Repair a company** (round s111): `ledgerly repair` builds the stored tables again from the event
  log, after a checked copy of the file. It lists every difference first, and adds one entry to the
  log that says who repaired it, when, what differed, and the name and SHA-256 of the copy. A file
  whose log is damaged, cut or altered is refused and not changed. One whose tables may be newer
  than its log is refused too, unless you give `--trust-log`: a log whose newest entries were cut
  off looks the same, so compare the entries listed with your papers and backups first.
- **New company from the command line** (round s111): `ledgerly create-company` makes a company file
  as the setup screen does.
- **Post from the command line** (round s111): `ledgerly post` saves groups, ledgers and vouchers
  written as JSON, all or none, and prints the voucher numbers. Stock lines are not taken.
- **Open for reading only** (round s111): the app opens a company it cannot write, says so above
  every screen, and refuses changes with the reason.
- **Wide tables by keyboard** (round s111): Alt+PgDn and Alt+PgUp scroll them sideways, also
  while typing. The keys are in the keyboard map.
- **A long ledger says that its card is under the table** (round s111): a click on the line goes to
  the card.
- **Pay on duty in Form 138** (round s111): the statement form asks whether the amount paid counts pay
  for travel or conveyance on duty.
- **Professional tax** (round s111): Tripura from November 2018 to December 2023; nil in Odisha from
  April 2026, and in Himachal Pradesh and Haryana; an employee who joins inside a month in Gujarat.
- **PF** (round s111) from the December 2025 wage month, with admin charges for every month.
- (round s111) GSTR-3B 3.1(c) and 3.1(e) are net of credit notes on exempt, nil-rated and non-GST
  lines. The official texts do not settle whether such a line belongs in GSTR-1 Table 8 or Table 9B,
  so GSTR-1 puts it in neither: Table 8 is shown before the note, the note is named with what to
  enter on the portal, and the JSON file is refused for that month. The note's taxable lines, the
  HSN summary and Table 14(a) are still worked out.
- (round s111) GSTR-9 takes credit notes on exempt, nil-rated and non-GST supplies in row 5H, and
  rows 5D to 5F are before them.
- (round s111) An advance refunded in a later month: GSTR-1 Tables 11A and 11B and GSTR-3B 3.1(a)
  are worked out, and the GSTR-1 screen names the tax to claim in FORM GST RFD-01. What is left of a
  part-refunded advance can still be set against an invoice.
- (round s111) Credit and debit notes to a UIN holder are in GSTR-1 Table 9B under the UIN, and in
  GSTR-3B.
- (round s111) The 180-day rule works out a bill with a return or price cut: the debit note comes
  off the bill's value and its credit.
- (round s111) GSTR-3B takes the change in tax of the amendments and late documents of earlier filed
  returns, less what the GSTR-3B of their own month already had, and says so on the screen and in
  the export; it is refused while that is not known.
- (round s111) "Opening bills of a party" is found with Ctrl+K, also in a company that keeps only
  rupees.
- (round s111) CMP-08 and the GST returns lead to each other: choosing a GSTIN of the other kind
  opens its returns.
- **TDS on advances** (round s111): an advance for services with GST in it (type the GST the agreement
  shows separately, and tax is worked without it), an advance for goods above Rs 50 lakh in the year
  and the bill set against it, and bills that part-use two taxed advances with one reference. An
  advance the party pays back can be entered as a receipt against it; the tax already deducted stays.
  Where a later bill's tax turns on whether the sum paid back still counts, the TDS card (Alt+T) shows
  the tax both ways and asks; the answer is kept on the voucher.
- Schedule III, Division I Balance Sheet and Statement of Profit and Loss (Companies Act, 2013, as
  on 1 September 2026), opened from the palette or `ledgerly export schedule3-balance-sheet` and
  `schedule3-profit-and-loss`, with the previous year beside this one. Schedule III heads (`ledgerly
  schedule3`) is where you choose the head of each group, ledger and stock group; nothing is chosen
  for you, and while an amount has no head the report lists it by name and amount instead of showing
  a statement. A part of a year beside a whole one says so (round s111).
- **Bill reader** (round s112), part of the assistant, which stays off in this release: it reads a
  bill's amounts where they stand on the page, its item rows, and JPEG and PDF files. What it cannot
  tell it leaves out. Measured on drawn bills, it takes about two thirds of a PDF
  laid out in a way it was not written for, and less of a picture. Of a real phone photo it takes far
  less: on twelve kept aside, 11 of 52 main fields (4 before round s113) and 5 of 139 item amounts.
- (round s113) Bill reading, still off in this release, does better on phone photos. A photo or scanned
  page on its side or upside down is turned before it is read, and shown so. A tax invoice with a
  credit-note column or table is no longer refused. A date with its time, a rupee sign returned as `?`,
  a round-off written `0.04-`, a supplier's name under `Name & Address` and labels in a block that
  leans by itself are read. An expiry or licence date is never the bill's, a net amount never stands
  in for a total the bill names, a discount or tax of 0.00 changes nothing, and a figure that may have
  lost its decimal point is left out. Item tables of distributor bills are read where their headings
  can be; cases, dozens, free quantities and two discounts are said, not guessed.
- (round s114) Bill reading, still off in this release, does better on PDFs. Tax lines printed under the
  goods, as Tally prints them, are no longer read as goods; one whose ledger name says nothing is
  reported. The sum printed under the goods is no item. A total after a rupee sign the PDF does not name
  is read and waits for you; `CGST - 0%` is a rate; the last of three figures beside `Total` is the
  total only when the others add up to it. The supplier's name can be taken from `For ...` at the foot,
  to be confirmed, and a sentence that mentions a proforma no longer refuses a tax invoice.

### Changed

- (round s111) A stock journal within one GSTIN is no longer named as not checked. One between two
  GSTINs, or to the company's place in a State without a GSTIN, is refused when saved, asking for a
  tax invoice. One saved earlier is named, and holds back GSTR-1, GSTR-3B and GSTR-9 of the GSTIN
  the goods left.
- (round s111) A GSTIN that a godown is under cannot be removed from the company.
- **Employer's NPS contribution** (round s111): in the regular regime the limit on its deduction
  follows the kind of employer.
- **TAN, BSR code and challan number** (round s111) are checked for their shape when entered; what a
  company file already holds is kept until it is changed.
- **An advance is refused** (round s111) while it is not clear which of the party's other advances with
  one reference a bill used; such an advance was counted twice towards the year's limit.
- **A pull no longer stops for one voucher** (round s111): the rest comes in, and each voucher left
  out is listed first with its type, number, date and reason, under "NOT COMPLETE". Pull again once
  it is corrected. `import-tally` then exits with 3.
- **PF at 58 and 60** (round s111): the month of the birthday is refused unless the employee is shown
  to be outside EPS.
- **A pay head in use** (round s111): whether it is taxed cannot change while posted payroll vouchers
  hold it, because Form 16 and Form 138 read the posted months by it. Create another pay head.
- (round s111) A GSTR-1 Table 7 row, and from September 2024 a GSTR-1 Table 14 row and a GSTR-3B
  3.1(a), 3.1(b), 3.1(c), 3.1(e) or 3.1.1(ii) figure, below zero is shown with its minus sign
  instead of being refused. The JSON file is still refused for such a month, and the payment of tax
  when 3.1(a) or 3.1(b) is below zero, with the reason.
- (round s111) The 180-day rule no longer refuses a purchase paid on account, or from a supplier
  whose ledger is not kept bill by bill, when nothing was left to pay that supplier on some day of
  the 180.

### Fixed

- **E-invoice of a deemed export** (round s111) had supply type B2B; it is now DEXP. Check any
  already uploaded.
- **Imports that stopped on stock items** (round s111): the costing method "Avg. Cost", an empty stock
  list on a voucher and a quantity in two units no longer stop a whole pull.
- **Delivery and receipt notes in an import** (round s111): a note and its invoice with one tracking
  number move the goods once, not twice. An invoice whose note is missing is named. Pull again to
  correct earlier pulls.
- A credit limit typed while a save was running was replaced when the save came back. The
  MSME suppliers form had the same fault: it closed with the later typing, and could close another
  entry's form (round s111).
- **Pulling again after tracking numbers** (round s111): a locked period, foreign currency amounts or
  an address of delivery no longer stop the pull. Stored GST and an Order No. entered here are kept,
  and what cannot be kept is named.
- **Debit notes with a tracking number** (round s111) are imported when they fit the receipt note.
- **Rejections In and Rejections Out in the import** (round s111): voucher types under these names,
  which our own export writes, were refused. They come in now.
- **Opening bills with a comma in the name** (round s111): they can be saved again. Put such a name
  in double quotes.
- **TDS and TCS outstanding on a past day** (round s111): tax paid after the day is shown as
  outstanding on it, salary tax too. It was left out, so the tax of March paid in April was missing
  on 31 March.
- **GSTR-9 rows 4G and 4H** (round s111): a month whose credit notes are more than its sales no
  longer holds them back.
- **Refusals name the voucher** (round s111): when a bill cannot be changed because another voucher
  settles it, that voucher is named by type, number and date. The TDS working names earlier bills by
  type and number.
- **TDS lists and refusals name the voucher** (round s111): `ledgerly tds` lists end each row with
  its type and number, and the return and statement file name payments the same way.
- **Assistant answers** (round s111): an answer in several parts, or after the model's thinking, is
  read. One that was cut off or declined is not used, and the message says so. The assistant stays
  off unless you turn it on.
- **Cheque Register** (round s111): a cheque the bank cleared after the period's last day is shown as
  unreconciled, as the bank reconciliation of that day has it. A cheque dated before its voucher
  counts from the voucher's date.
- **Words and columns are whole on a 1024 window** (round s111): the count of open bills, the day
  book's Origin column, CMP-08's rows, the bank lines' card and a ledger's open bills.
- **More of the app is in Hindi** (round s111): GSTR-1 table names, the bill and cost centre boxes,
  the import steps, the audit card and the totals of a voucher.
- **A message ends with one full stop** (round s111): a reason that brought its own no longer gets a
  second.
- **TDS and TCS statement files** (round s111): the official File Validation Utility refused every
  Form 26Q file for the deductee code, Forms 26Q, 27Q and 27EQ for a short party number, Form 27EQ
  for the residence fields, Form 138 for an empty count and book-entry deposits for their date. All
  are corrected, and the suggested file name is short enough for the utility to open. A name not in
  plain English letters, or a previous token number that is not 15 digits, is refused with the field
  named.
- **GSTR-1 file** (round s111): Table 12 no longer has the total value, which GSTN's published
  schema refuses beside a rate, and its quantities have two decimals. Document, shipping bill, port
  and operator numbers and negative amounts that the schema refuses are refused with the field named.
- **E-invoice** (round s111): a round-off of 100 rupees or more is refused.
- **XML import** (round s111): a voucher the file asks to delete, cancel or alter, and a master it
  deletes, are listed and no longer added. An opening balance given only under another name is listed,
  not taken as nil. Items costed at "Avg. Cost", bills rounded down and sales that name their party
  only on its line come in. One voucher that cannot be read no longer stops a voucher file. Masters
  among vouchers, and vouchers among masters, are said.
- **Hindi** (round s111): 392 strings corrected, about 40 of them in meaning, such as the credit
  column, reversed credit, receivables and closing stock. "e-Invoice" is ई-बीजक, not ई-चालान. No
  native reader has checked them.
- **docs/signing.md** (round s111): Apple's requirements added; the SignPath steps are marked as not
  checked against current pages.
- (round s111) A taxable sale, credit note or customer debit note saved with no tax line is a
  mismatch in GSTR-1 and is named by GSTR-3B; before, the returns showed the tax worked out although
  the books held none. The reason says what to enter, also for a bill from before the books began
  and for a commercial credit note (CBIC Circular 92/11/2019-GST).
- (round s111) The list of ledgers no longer covers the reverse-charge, input credit, tax payment
  and advance cards of a voucher.
- (round s111) The sample company's four open sales bills state their tax.
- (round s111) The tax amounts of an input credit journal are typed in boxes wide enough to read; they
  were 40 points wide.
- **Bills receivable and payable, ageing and the reports built on them** left out, without saying so,
  what was entered for a party before it was kept bill by bill. It is on account now, and the reports
  come to the ledger's balance; the MSME reports and the 180-day rule for input credit take such
  payments as tied to no bill (round s111).
- What is typed while a form is being saved is no longer lost or replaced when the save comes back:
  it waits, and then goes to the form. A form opened meanwhile is not closed (round s111).
- A stat payment of TDS or TCS that is refused keeps the challan typed for it (round s111).
- An alias with a comma in it became two aliases when its master was altered. It is shown in quotes
  in the form and stays one (round s111).
- A company with a foreign currency, very many vouchers and thousands of parties waited minutes for a
  Balance Sheet. That, the outstandings, credit limits, MSME reports and month registers are now many
  times faster, with the same figures (round s111).
- A long column heading in a report is on two lines instead of cut (round s111).

### Security

- (round s113) On Linux, `zbus` and `zvariant`, the libraries through which the app speaks to the
  desktop, are updated for three published flaws: a message from another program could cut the app off
  from the desktop bus, use up its memory or stop it.
- The new Schedule III statements need the right to the Balance Sheet or the Profit & Loss A/c as
  well as to the Analysis Reports; the Cash Flow Projection needs the Outstandings and the Ledger, and
  the reports of interest and deductions on bills the Outstandings (round s111).

## [1.1.0] - 2026-12-22

### Check after upgrading

- **Verify each company file first** (round s110): run `ledgerly verify`. It now
  also finds events cut from the end of the log, an altered company record, damaged pages and stored
  tables that do not agree with the log, and then exits with 1. A company whose stored tables
  disagree with its log is refused a backup too, and there is no repair command. `verify`, backups
  and restores take longer.
- **Stock values and profit, past years included** (round s110): goods returned by
  customers come back at cost instead of the selling price, average cost starts again each financial
  year from last year's closing value, and FIFO and last purchase cost are corrected. Closing stock,
  gross profit and the Balance Sheet of earlier periods can change; compare them with what you have
  reported.
- **Profit & Loss A/c** (round s110): memorandum and reversing journal vouchers were
  counted in it and no longer are. Profit changes in books that have them.
- **Trial Balance** (round s110): from the second year, income and expense start at
  nil and earlier profit is in Profit & Loss A/c. In the first year the items' opening stock has a
  line of its own, so the difference in opening balances can change.
- **Opening stock entered twice** (round s110): when a Stock-in-Hand ledger has an
  opening balance and stock items have opening stock, the Profit & Loss A/c and the Balance Sheet
  are refused. Remove one of the two.
- **GSTR-3B may now refuse a month it used to show** (round s110): when an item or
  party was changed after an invoice was saved, so that the saved tax no longer fits, the invoice is
  named. Open it and save it again. Compare months already filed, because their figures could be
  wrong.
- **Late credit notes and late purchases in GSTR-3B** (round s110): a credit note
  dated in November against an invoice of the year before no longer reduces tax, and credit on a
  supplier's invoice past the time limit goes to table 4(D)(2) without a mark. Choose the GST filing
  frequency and mark GSTR-3B as filed, or some of these are refused because the dates do not settle
  them. Record the day an annual return was furnished with `ledgerly gst-facts annual-return`.
- **Sales with a wrong place of supply** (round s110): a place typed for one
  customer stayed when another was chosen, so a sale could be saved with IGST in place of CGST and
  SGST, or the reverse. Saved sales are not found or changed; look through them.
- **Invoices dated again after filing** (round s110): an invoice in a GSTR-1
  recorded as filed that was moved to a later month is reported twice. The amendment list names it;
  put its date back.
- **Customers and suppliers who registered, cancelled or changed GSTIN** (round s110): add the change with its date on the ledger, or every month is read with the one registration
  on it.
- **Imported books** (round s110): pull again, or import the file again with
  overwrite, to join purchases of several items on one ledger. Give cash sales that name a
  registered buyer that buyer's ledger, here and in the source. Look at items that became exempt: an
  earlier import could leave the old rate running, and importing again names them.
- **A company with several GSTINs** (round s110): record which GSTIN each earlier
  GST voucher belongs to ("GSTINs of the company", or `ledgerly gstin record`); returns of every
  period wait until none is left. The filing frequency is chosen again for each GSTIN.
- **Ledgers created after another ledger was deleted** (round s110): a new ledger
  could take the deleted one's transporter declaration, nature of payment, TCS or MSME details. Old
  books are not repaired; check the details of such ledgers.
- **TDS payments** (round s110): look for a payment made by duplicating another,
  which counted its challan twice; for one payment that covers deductions before and after 31 March;
  and for payments posted with paise, which are corrected from the Challans tab or with
  `ledgerly tds challan --rounding-ledger`. A late payment must be answered for interest (0 is an
  answer) before the statement file is written.
- **TDS at 20% for want of a PAN** (round s110): a party with a GSTIN and no typed
  PAN was taxed at that rate. Cancel such a voucher and enter it again; it cannot be altered.
- **Purchases above Rs 50 lakh from one supplier** (round s110): tax missed on an
  earlier bill now stops the supplier's next bill, which says which bills to save again or to cancel
  and enter again.
- **TDS on rent from 1 April 2026** (round s110) is worked only when the rent ledger
  has one of the two new natures of payment. Enter rent one month at a time.
- **PF for September 2026** (round s110): vouchers with wages above Rs 15,000 and
  employer heads "On PF Gross" were too low. Cancel them and post them again.
- **West Bengal professional tax from October 2026** (round s110): new slabs are
  reported but were not read, so it is refused. Check by hand what you have posted from October
  2026.
- **ESI already posted** (round s110): cover was judged on pay after absence and is
  now judged on the full monthly rate. Check employees with absences whose rate is above the
  ceiling.
- **Before the next payroll** (round s110): enter attendance (0 is accepted) for
  every type a pay head pays on, and production; fill in "Date of joining for EPS" and "Confirmed
  outside EPS after 17-09-2026" where they apply; and say which pay heads are basic pay or DA if the
  employer pays into NPS. Where allowances are more than half of all pay, PF below the ceiling and
  ESI are refused. The payroll ledger must be a payable, bank or cash ledger.
- **Invoices look different** (round s110): the line "Goods once sold will not be
  taken back." is gone. Type your own terms under Company details, Invoice printing. A tax invoice
  without an IRN is marked as the original for the recipient unless you choose otherwise, and
  "Authorised signatory" is printed until you set your own words.
- **Security levels lose rights** (round s110): a voucher type now needs Print
  before its vouchers can be printed, so a level with only Create or Alter cannot print its
  invoices. GST workings, payroll, TDS and TCS, banking, stock positions and the export of the
  assistant's log now follow the level as well, and a level that denies all reports loses payroll
  and TDS too. Look at each level before users sign in.
- **Stock below zero** (round s110): a company that never chose starts with "ask",
  whatever an older file stored, because the old setting did nothing. Choose refuse or allow in
  Company details or with `ledgerly stock policy --set`.
- **Bank charges booked twice** (round s110) from overlapping statements are not
  found for you. To remove one, alter it to take out its bank date, then delete it.
- **Scripts** (round s110): `ledgerly export gstr3b`, `export cmp08` and
  `export gstr9` exit with 3 when the file is written but a part is not worked out. `export gstr3b`
  does so until a filing frequency is chosen, and `export gstr9` until `ledgerly gst-facts operator`
  is answered. `tds pay` refuses tax with paise unless `--rounding-ledger` is given.
  `payroll masters` prints a name column more. A ledger name that fits two names differing only in
  capitals is refused. A voucher worked out on books that another program has since changed is
  refused; run the command again.
- **Old company files with a password or security control** (round s110) are now
  upgraded in the app too, after a backup, when a user who may change the company opens them. Do not
  save one encrypted file from this version and an older one at the same time: the older one takes
  no lock.

### Added

- **Several GSTINs in one company** (round s110): a GST voucher records which of the
  company's GSTINs it belongs to. That GSTIN's State decides the tax, and invoice, note and challan
  numbers, GSTR-1, GSTR-3B, GSTR-9, the 2B reconciliation and credit are kept for each. "GSTINs of
  the company" and `ledgerly gstin` add a GSTIN and record earlier vouchers. Supplies between your
  own GSTINs, CMP-08, Rule 42, reverse-charge documents, and the printed invoice, e-invoice and
  e-way bill of any GSTIN but the first are refused in words.
- **Remove a GSTIN added by mistake** (round s110), on the "GSTINs of the company"
  screen or with `ledgerly gstin remove`, while no voucher, return or other record names it. The
  company's first GSTIN cannot be removed, nor one with an imported 2B file.
- **GST registrations that change on a date** (round s110): a customer or supplier
  who registers, cancels, moves State or changes GSTIN is recorded from a day on the ledger, and
  earlier months stay as they were; an import reads such changes where the file gives them. The
  company's own registration can change between regular and composition from a day
  (`ledgerly gst-type`). A return that would span the company's change is refused with its date, and
  a period already filed as regular cannot become composition.
- **GSTR-1 amendment tables** (round s110): record that a GSTR-1 was filed
  (`ledgerly gstr1-filed record`), and `ledgerly export gstr1-amendments` lists tables 9A, 9C, 10
  and 11(II) of a later return, with the change in tax and the last day. What the portal does not
  take, or no source settles, is named and left out. GSTR-3B does not include the change in tax.
  Inserting a voucher no longer renumbers one in a filed period.
- **Annual return date, late credit and GSTR-9 rows** (round s110):
  `ledgerly gst-facts` records the day an annual return was furnished and whether the company pays
  tax as an e-commerce operator. GSTR-3B puts credit past the time limit in table 4(D)(2), and
  GSTR-9 rows 5C1, 4G1 and 4H are worked out when the books and that answer allow it.
- **Input credit after a cancelled registration is restored** (round s110): record
  the orders with `ledgerly cancellation record`. Returns of the cancelled days then take credit for
  thirty days after the revocation (CGST Act s.16(6)), and the unpaid bills screen shows the later
  day.
- **e-Invoices for reverse-charge self-invoices** (round s110), needed from 1
  January 2027 for purchases from unregistered suppliers: JSON, report, IRN and cancellation from
  the purchase, and `ledgerly edoc` with `--self-invoice`. e-Invoice JSON dated from that day
  carries schema version 1.2; the portal's acceptance is not observed. Imports of services are
  refused with the reason.
- **GSTIN checks on imported sales and purchases** (round s110): when the source
  gave a GSTIN that the party's ledger does not have, the import names the voucher. GSTR-1 lists
  such sales under "Check before filing", and `export gstr1` names them on standard error. Nothing
  is refused.
- **GST rate and taxability on the stock item form** (round s110), with the date
  they apply from, also with Alt+C on an invoice. Past vouchers keep the rate in force on their
  date; a saved entry changes only with "Correct a past entry" on.
- **MSME supplier dues** (round s110): keep each supplier's enterprise class, Udyam
  number, trade and agreed days with dates, and the day a purchase was accepted. The MSME Supplier
  Dues report shows the last day to pay, days late and what is overdue; the MSME Year-end
  Disallowance works out a closed year. Both export, and run from the command line; `ledgerly msme`
  keeps the details. A bill the Act's words or the books do not settle is refused and named.
  Interest is not worked out.
- **Credit limits** (round s110): a limit and a check for overdue bills for each
  customer or supplier, on the Credit limits screen. A voucher that would pass them is held with the
  figures; the company chooses whether it can be saved after one confirmation (the default, kept in
  the audit trail) or not at all. Imports and the command line follow the same choice. New report:
  Parties Over Credit Limit.
- **Statements of account, payment reminders and balance confirmations** (round s110) as PDFs for one party or many: Alt+L on Bills receivable, Bills payable and a party's
  vouchers, "Statements and letters" in Ctrl+K, or `ledgerly party-docs`. You can change the
  wording. Parties left out are listed with the reason, no file is replaced, and nothing is sent.
- **Invoice printing settings** (round s110): your own terms, a bank account for
  payment, the signatory line and a PNG logo (Company details, Invoice printing, or
  `ledgerly invoice-printing`), and the marked copies to print. Each copy gets its own mark.
  `ledgerly print-voucher` writes a voucher to a PDF.
- **Delivery challans and orders print** (round s110): a delivery note prints as a
  challan in three marked copies, with tax only when the note charges it, and sales and purchase
  orders print. Goods sent outside India, cess on a challan and orders with ledger lines are refused
  with the reason.
- **More on printed invoices and notes** (round s110): reverse charge yes or no, the
  buyer's State code, discount and cess columns, the export or SEZ endorsement, and the original
  invoice on a credit or debit note.
- **Sales and Purchase Registers, optional and post-dated vouchers** (round s110):
  both registers open by month from the reports menu and Ctrl+K, down to the voucher. Ctrl+L marks a
  payment, receipt, contra, journal, invoice or note optional, and Ctrl+Shift+T marks a payment,
  receipt or contra post-dated. A voucher with a bank date cannot be made optional.
- **Stock checks at saving** (round s110): a voucher that takes an item, godown or
  batch below zero is asked about, refused or allowed, as the company chooses. Goods returned cannot
  be more than the note or invoice moved. A receipt note and a delivery note may share a number, and
  `ledgerly stock note --line` takes quoted item names.
- **Godowns, stock journals and e-way bill distance** (round s110): Alt+C creates a
  godown from a voucher's godown box and a ledger from a stock note's party. A stock journal shows
  the side of each line. The distance of an e-way bill is kept, and an extension with a greater
  remaining distance is refused.
- **TDS on more vouchers** (round s110): a voucher with several natures of payment,
  a purchase invoice with stock items, and rent from 1 April 2026 (2% on machinery, 10% on land,
  buildings and furniture, above Rs 50,000 a month). An advance to a goods supplier can be paid
  while the year stays within Rs 50 lakh.
- **TDS challans and returns** (round s110): a payment holds the rounding to a whole
  rupee, interest and late fee, and shows the interest on a late payment. The return tab goes back
  quarter by quarter (Page Up and Page Down) and lists sums with no tax. Transporters' declarations
  are kept by year, and Forms 26Q and 140 write them and nil certificates under a nil challan; that
  file has not been run through the validation utility.
- **Income tax on salary** (round s110): surcharge with marginal relief above Rs 50
  lakh, the employer's NPS contribution, salaries of 2025-26, and an employee without a PAN where
  the Act settles the rate. Form 16, 24Q and 138 stay limited to 2026-27.
- **Professional tax for more States** (round s110): Andhra Pradesh (from March
  2021), Nagaland (from February 2013, except wages of Rs 9,000 to below 12,000), Assam (November
  2014 to March 2025, except a wage of exactly Rs 15,000), and earlier months in Karnataka (from
  April 2023) and Telangana (from June 2014). Delhi and Uttar Pradesh are nil for 2026-27, read from
  their State budgets and not from a law.
- **ESI cases** (round s110): cover goes on to the end of the contribution period
  when pay rises above the ceiling, and an employee on fixed monthly pay of up to Rs 176 a day pays
  no share.
- **A company's first payroll in the app** (round s110): choose the payroll ledger
  on the process tab (Alt+L) and type amounts such as advance recoveries for each employee. Amounts
  left blank are named as nil before posting.
- **Due dates on opening bills** (round s110): a line takes a due date or credit
  days, such as `30 days`, so opening bills are aged like others. The form shows the bills already
  saved for the ledger.
- **Main statements from the command line** (round s110):
  `ledgerly export trial-balance`, `balance-sheet`, `profit-and-loss`, `day-book`, `ledger-vouchers`
  and `outstandings` write CSV or XLSX. They exit with 3 when a figure in the file could not be
  worked out.
- **Check against a masters file on the import screen** (round s110), as
  `ledgerly check-file` does, with Esc to cancel.
- **Companies in a read-only folder** (round s110): `ledgerly verify`, reports,
  exports and `ledgerly backup --to` work on a plain company there. The desktop app does not open
  one and says why.
- **Engine work without screens yet** (round s110): scenarios by voucher type,
  ledger and group filters on the Trial Balance and the budget variance, a voucher type filter on a
  ledger's vouchers, and the final working of common credit for real-estate projects (CGST Rules
  42(3) to (6) and 43(2) to (5)).
- **Group companies: period, F3 and Hindi refusals** (round s109):
  Alt+F2 (or F2) on a group's report opens the same From and To field as other reports, filled with
  the period on screen; the reports are added up again for those dates, the as-of date is the
  period's end, the sub-title shows the dates and an export uses them. Dates before the group starts
  or before a member's books are refused in words naming the group or the member. F3 on a group's
  report lists the companies and the group companies; F3 from a company lists the groups too; Enter
  opens either and Esc goes back to where F3 was pressed. Every refusal the group screens show (a
  member that cannot be read, a period refused, the form's refusals, print) is a typed kind from
  the API worded in English and Hindi by the screen. Mock states in English and Hindi.
- **Group companies** (round s108): a group of two or more member
  companies and a start date, kept in a file of its own beside the company files; its Trial
  Balance, Balance Sheet and Profit & Loss A/c are the sum of the members' own reports for the same
  dates, and with a column for each member and the total (Alt+N, Member Companies) they equal each
  member's report row for row. The company picker lists the groups, and creates (Ctrl+Shift+N),
  alters (Ctrl+Enter), deletes (Alt+D, members untouched) and opens them; the reports are added up
  off the screen's thread, export to CSV and Excel, and print is refused in words. Members are
  opened for reading only at every report; a member that is missing, password-protected, newer,
  damaged or under security control refuses the report and is named. Balances between members are
  not removed, and the report says so. Mock states in English and Hindi.
- **E-invoice for a debit note raised on a customer** (round s107):
  the saved note maps to the IRP's JSON with document type DBN, the invoice it raises as the
  preceding document and positive amounts; a price rise of a service is written with no quantity
  or unit, and one of goods with quantity 0 and its unit code, as the schema asks (the portal's
  own acceptance is not observed); an SEZ, overseas, reverse-charge, e-commerce, deemed-export or
  exempt note is refused naming the note. The e-invoice report's subtitle names debit notes. The IRP's answer is recorded (also from a bulk result
  file), prints on the note, and the IRN is cancelled within 24 hours as an invoice's; the
  e-invoice report lists the note as DBN, the bulk export writes it, and `ledgerly edoc einvoice
  --debit-note` finds it. An e-way bill for a debit note is refused, as no goods move. A debit note
  to a supplier stays refused. Mock states `balance-sheet.voucher-debit-irn`,
  `balance-sheet.voucher-debit-irn-recorded`, `balance-sheet.voucher-debit-ewb-refused`,
  `balance-sheet.voucher-debit-goods` (the goods note exported), `einvoice.debit-note` and their Hindi pair.
- **Stock Summary by stock valuation method** (round s106): Alt+N on
  the Stock Summary offers Stock Valuation Methods, which adds a column of the closing value under
  FIFO, Average Cost and Last Purchase Cost after the report as it stands, for each item, each
  godown row and the total, from the same valuation as the profit and loss and the balance sheet,
  so a column's total is their closing stock under that method. A method that cannot value an item
  refuses that item's cell and the column's total, naming the item. CSV and XLSX export carry the
  columns; print of the summary is still refused in words. Mock states `stock-summary.auto-column`,
  `stock-summary.methods`, `stock-summary.methods-refused` and `hi.stock-summary.methods`. Also
  tests for the debit note on a customer that had none (`s106_customer_debit_cases.rs`).
- **A debit note raised on a customer's invoice** (round s105):
  Alt+U on a debit note says it is raised on a customer (CGST Act s.34(3)); the note then debits
  the customer, credits the sales and tax ledgers, keeps the invoice's number and date, takes the
  increase as an amount with no quantity, and prints as a Debit Note. GSTR-1 lists it in Table 9B
  (or Table 7 for a small unregistered sale) and Table 13, and GSTR-3B 3.1(a) takes it in the month
  of the note. Table 12 takes its value and tax (since round s110); export, SEZ, e-commerce,
  reverse charge,
  composition and an untied note are refused naming the note; its e-invoice follows in round s107. A
  purchase return is unchanged. Mock states `debit-note.customer`, `debit-note.customer-print` and
  `gst.gstr1-customer-debit`.
- **Deleting a voucher that renumbers asks what holds the later numbers** (round s104): a deletion that would change the number of a voucher with an e-invoice or
  e-way bill record, in a month marked filed, or named by its number on another voucher is no
  longer taken silently. Alt+D says how many vouchers change number, with the first and last
  change, and when one is held it says so and asks to delete the voucher and leave the later
  numbers as they are (the deleted number stays unused), or to go back; `voucher delete
  --keep-numbers` does the same from the command line. Files that already hold a deletion read as
  they did. Mock states `day-book.delete-question` and `day-book.delete-held`.
- **Several vouchers from bank lines** (round s104): on the bank
  screen Space marks waiting lines, and Alt+C then makes a voucher for each in one save, with a
  common ledger or a ledger per line. Each is a payment (withdrawal) or receipt (deposit) dated
  its own line and matched to it in the same change; if any one is refused none is saved and the
  message names the line. Saving them as optional vouchers and the consolidated voucher are not
  built. Mock states `bank.marked-lines`, `bank.multi-voucher` and `bank.multi-refused`.
- **A voucher's place in its day, and Add and Duplicate that renumber** (round s103): the Day Book, the registers and the ledger vouchers list the vouchers of one
  date by their number inside a type, so an inserted voucher is shown where its number puts it
  and not last on its date; vouchers of other types keep their places, and nothing is renumbered,
  recomputed or stored by the order (a ledger's running balance follows the rows, its closing
  balance is the same). Alt+A and Alt+2 give the new voucher the number after the last voucher of
  its type on or before its date (the date may be changed first) and move the later ones up, after
  asking; with none later nothing is asked. Retain, and types whose numbers never move, take the
  next free number and are never refused. When a number that must move is held (locked, filed,
  e-invoice or e-way bill record, named by another voucher), the screen says why and asks to save
  with the next free number or go back. Key hints for Alt+I, Alt+A and Alt+2 on registers and
  ledger vouchers, in English and Hindi. Mock states `day-book.insert-done`,
  `day-book.add-question` and `day-book.add-held`.
- **Insert, add and duplicate a voucher in a list** (round s102):
  Alt+I on a voucher opens the entry screen for a voucher that stands before it. A type that
  renumbers gives the new voucher the number of the one it stands before and moves the later ones
  of its type, series and restart period up by one, in one change that is in the audit trail and
  survives closing the file; a type that retains numbers gives it the next free number and changes
  no other. Saving asks first, saying how many vouchers change number and the first and last
  change; Esc keeps editing and nothing is written before Enter. An insertion that would change a
  number given to someone outside is refused naming the voucher: a locked period, an e-way bill
  record, a month marked filed, a number another voucher names, a number not written as the type
  writes it, or a type that keeps its numbers. Alt+2 opens a copy (lines kept; number, e-invoice
  and e-way records, bank date and bill settlements not) and Alt+A a new voucher on the selected
  voucher's day, in English and Hindi, in the key bar and the shortcuts list. Mock states
  `day-book.insert-question`, `day-book.insert-plain` and `day-book.insert-refused`.
- **Auto Column, Stock Valuation Methods, on the Profit & Loss A/c and the Balance Sheet** (round s101): Alt+N lists Stock Valuation Methods last, for a company that
  values stock items. The report then shows the column as it stands (each item at its own method),
  then one column for FIFO, Average Cost and Last Purchase Cost, headed by the method in English or
  Hindi. In a method's column every item is valued by that method, whatever its own is, and the
  opening stock of a period by the same method; each Balance Sheet column takes its profit from the
  same stock as its stock row, so each balances. A method that cannot value an item refuses the
  whole report, naming the item and the method; no column shows a blank or a zero in its place.
  A company that enters its closing stock by hand, or has no stock items, is not offered the choice
  and is refused by the engine. Export and print show the same columns. LIFO and Average Price,
  which the help names, are not offered (LIFO is left out by design; Average Price is not a method
  here), and the Stock Summary has no such columns yet. Mock states `profit-and-loss.methods`,
  `profit-and-loss.methods-refused` and `balance-sheet.methods`.
- **Closing stock by date on a Stock-in-Hand ledger** (round s100): a
  company that does not value its stock items enters the stock on hand as a date and a value on a
  ledger under Stock-in-Hand, in the ledger's alteration screen (add, change or clear a row from the
  keyboard; a date twice, a date before the books begin and an amount that cannot be read are
  refused). The Profit & Loss A/c, Balance Sheet, Ratio Analysis, Funds Flow and Auto Column take
  one stock figure from those values: a period closes on the value entered for its last day and
  opens on the value entered for the day before it (the ledger's opening on the first day), so the
  months after the first are no longer refused and the Balance Sheet balances. A date with no value
  is refused, naming the ledger and the date to enter. A ledger with no value, and a company that
  values its stock items, get the same reports as before; values found beside valued stock items
  are refused. A re-pull keeps the values typed here. English and Hindi text, mock states
  `masters.ledger-closing-stock` and `masters.ledger-closing-stock-error`.
- **Sales through an e-commerce operator reach GSTR-1 Table 14 and GSTR-3B table 3.1.1(ii)** (round s99): a party ledger can be marked as an e-commerce operator with
  its GSTIN, and a sales invoice names the operator and says whether section 52 (the operator
  collects tax at source) or section 9(5) (the operator pays the tax) applies; the choice is never
  guessed. GSTR-1 lists a section 52 sale in Table 14(a) as well as in its own table, and a section
  9(5) sale of services in Table 14(b) only, both by operator and net of credit notes; a credit
  note follows its invoice. GSTR-3B puts a section 9(5) sale in 3.1.1(ii) instead of 3.1(a), and
  GSTR-1 and GSTR-3B agree on it. Refused, naming the voucher: a section 9(5) sale of goods or with
  an exempt, nil-rated or non-GST line, a note with no invoice found, and a note that takes a Table
  14 row or 3.1.1(ii) below zero. The JSON file does not carry Table 14 (no source read gives its
  keys), so it is refused for a month that has it. The operator's own side (3.1.1(i), Table 15) is
  not worked out. A sale on which the operator pays the tax (section 9(5)), and a credit note on it,
  posts no output tax and debits the party the taxable value; the tax is worked out for Table
  14(b). Table 14(a) includes the exempt, nil-rated and non-GST lines of a section 52 sale, with no
  tax. A debit note on a sale through an operator is named and the table is held back.
  An
  e-invoice for a section 52 sale carries the operator's GSTIN; one for a section 9(5) sale is
  refused, as the operator issues it. A company with no operator gets the same returns as before. English and Hindi
  text, mock states `masters.party-ecommerce-operator`, `sales-invoice.ecommerce-*`,
  `gst.gstr1-ecommerce` and `gst.gstr3b-ecommerce`.
- **TDS on an advance payment, and on the bill that later uses it** (round s98): a payment to a deductee with an Advance reference takes its nature of payment and
  whether the amount has GST in it (Alt+J) and deducts the tax at payment, counted once for the
  year's limits. A bill set against the advance is taxed only on the part the advance did not
  cover; several bills on one advance, one bill on several advances and an advance larger than the
  bill work. A bill whose credit has only New and Against references is taxed in full beside an open
  advance it is not set against, and Alt+T names the advance; a bill with no bill-wise details or an
  On Account part beside an open advance, an advance with GST in it and a refund of such an advance
  are refused with the voucher named. An advance of the year before is worked counted and left out
  of the new year, and the bill is refused only when the tax differs. Cancelling, deleting or
  altering an advance a bill is set against is refused naming the bill. Alt+J on a payment shows
  only for a deductee in a company with TDS.
  The deduction is dated on the advance's payment in the challan working, the outstanding tax and
  the return; a company with no advances is unchanged. English and Hindi text, mock states
  `payment.advance-tds*` and `journal.tds-advance-*`.
- **Tax on advances received reaches GSTR-1 Tables 11A and 11B and GSTR-3B 3.1(a)** (round s97): Alt+J on a receipt with an advance reference asks whether the advance is
  for goods or services, the rate (or "rate not known", 18%, or not taxable) and the place of supply,
  and keeps them with the receipt; the amount received includes the tax. GSTR-1 shows 11A (received
  in the month and not invoiced in it) and 11B (received earlier and set against the month's
  invoices) by place and rate; GSTR-3B 3.1(a) adds the first and takes off the second, so the tax is
  counted once. An advance with no details, a refund of an advance and other cases it cannot work
  out are refused with the voucher named. The GSTR-1 file is refused for a month that has advances,
  and a return for a company with no advances is unchanged. English and Hindi text, mock states
  `receipt.advance-*`.
- **The stock summary refuses only the items it cannot value** (round s96): an item with a stock journal it cannot value, a receipt note tracking number, no standard
  cost or a purchase return whose value is not settled keeps its quantities and says why its value,
  rate and consumption are missing; every total that includes it says it is not shown, and the other
  items show as usual. The balance sheet and profit and loss still need every item and name the item
  and the entry. Returns now try opening stock, take one pool reading under average cost, work with
  thousands of purchases, and refuse a place that holds the quantity but not the amount. Mock state
  `stock-summary.item-refused`.
- **The stock summary screen draws a refused item in the mock's words** (round s96): "Not shown" in its value cells and after the total's label ("Not shown: no value
  for <items>"), with an amber note over the table giving the engine's reason for each item, beside
  the provisional note when both apply. The words are in the English and Hindi catalogues.
- **Item debit notes, cancelled and post-dated item vouchers no longer make every figure refuse**
  (round s96): a debit note with items (a purchase return) sends the
  goods back and takes their quantity out of stock; a debit note line with an amount and no quantity
  moves no goods. A cancelled voucher kept with item lines has no quantity and no value. A post-dated
  item voucher counts in stock from its date, as it does in the accounts. The closing value of an item
  that has a debit note with items is shown when the two readings of a return agree to the paisa (an
  issue at the costing method's cost, or taken off the purchase it came from: one price, standard
  cost, or nothing left) and refused otherwise, naming the item and the note and how far apart the
  readings are, because no page read says how a return is valued. A debit note line with an amount
  and no quantity comes off the first purchase under average cost (standard cost is unchanged; FIFO
  and last purchase cost are refused). GSTR-3B, the trial balance and the ledgers no longer refuse. A physical
  count above the book quantity, one on the same date as another movement, and a post-dated count
  are still refused.
- **Rule 42: the reversal of shared input credit, for a month and for the year** (round s95): Alt+R on GSTR-3B opens a report with each step per tax head (T, T1 to
  T4, C1, C2, E, F, D1, D2, C3) and the amount to reverse, T1 + T2 + D1 + D2 (T3 is already in
  4(B)(1)); Y shows the year worked out again against
  what the months reversed, the extra to reverse or the excess to claim again, the last day and that
  interest is due from 1 April. The credit used for one purpose only is typed on the screen (E) and
  kept; unmarked credit is treated as common and the report says so. A Journal can now be marked as
  a Rule 42 reversal (into 4(B)(1)), an extra reversal for the year (4(B)(1)) or a claim again
  (4(A)(5) and 4(D)(1)); blocked credit is not counted twice. The command line has
  `export rule42` (Ctrl+E on the screen saves the same text). In the year the journals are set first
  against T1 + T2 and a shortfall is shown on its own; a year not over is shown as so far; tax
  periods before the registration or the books are left out and named; marks that cannot be read make
  the working unsupported. Books with no exempt supply show nothing to reverse and GSTR-3B is unchanged.
  Mock states `gst.rule42-*` and `journal.itc-rule42`; Hindi in `hi.toml` and `hi.js`.
- **A delivery note says what its goods move for, and GSTR-1 Table 13 counts it in its row**
  (round s94): the delivery note screen has a "Goods move for" choice
  (Job work, Supply on approval, Liquid gas, Other cases), the command line takes
  `stock note --kind delivery-note --purpose ...`, and an alteration keeps the choice. A note with
  one is counted in row 9, 10, 11 or 12 of Table 13 with its first and last number, total, cancelled
  and net issued, in the screen, the file and the JSON; a cancelled note counts as cancelled and a
  note later invoiced still counts. A note with no choice (every note saved before) is still named
  as left out. When one row's numbers are mixed with those of other delivery notes the row is not
  counted and its notes are named, as no source says how the first and last number are given. The
  e-way bill of a job work note opens with Job work chosen (the command line takes it when
  `--sub-supply` is left out); for the other choices the user still picks, and a pick always wins.
  Mock state `stock-note.purpose`; Hindi in `hi.toml` and `hi.js`.
- **Input credit reversed and reclaimed by a journal, in GSTR-3B 4(B)(2), 4(A)(5) and 4(D)(1)**
  (round s93): a journal marked as a reversal (credit held back
  because the goods were not received, the supplier has not paid the tax, or another reason) puts
  its tax-ledger amounts in 4(B)(2) of the return its date falls in; a journal marked as a reclaim
  puts them in 4(A)(5) and again in 4(D)(1); 4(C) follows from the rows. A reclaim above what was
  reversed and not yet reclaimed, per tax head up to its date, is refused when the journal is
  saved, with the amount left; if the books still hold one (an import, an altered or deleted
  reversal) the return is not worked out and names the journal. The 180-day rule is not a reason:
  its reversals are worked out from the unpaid bills and an entered one would count twice. The
  payment of tax uses the credit after these journals. The GSTR-3B screen, figures sheet and
  command line show the rows only when there is such a journal; the notes no longer say 4(D)(1)
  is not worked out. Mock states `gst.gstr3b-journal-reversal` and `gst.gstr3b-journal-reclaim`;
  Hindi in `hi.toml` and `hi.js`.
- **Enter input credit reversals and reclaims on the Journal** (round s93 follow-up): Alt+J on a journal has a second nature, Input credit: reverse or reclaim, the
  reason, the other ledger, an amount per tax head, and the tax ledger of a head that has several.
  The card shows the amount left to reclaim on the journal's date and fills the lines; a reclaim
  that is too large shows the refusal. Such a journal opens for alteration with its marks kept.
  The payment of tax is no longer worked out as if a journal did not exist when its adjustment
  cannot be read; the GSTR-3B 4(A)(5) comparison with the portal counts the reclaim; the new
  GSTR-3B row labels are in Hindi, and `TABLE_WORDS` has its right length. Mock states
  `journal.itc-reversal`, `journal.itc-reclaim` and `journal.itc-reclaim-refused`.

- **Mark a purchase line ineligible for input credit, with its reason** (round s92): on a purchase, Alt+I steps the input credit choice (as the masters say,
  eligible, ineligible, ineligible for the time limit, ineligible for the place of supply): of
  the particular on an accounting invoice, and of the purchase ledger on an item invoice, where
  one choice covers every item posted to it and the line under the table names the ledger. The engine carries the choice to the line it makes, so the credit figure on the
  screen and GSTR-3B 4(B)(1) or 4(D)(2) follow it; an altered purchase keeps it. The ledger and
  stock item forms have the yes/no setting "Is ineligible for input credit?", and altering a
  ledger, group, stock group or stock item no longer drops a stored value. Mock states
  `purchase.input-credit-choice` and `purchase.input-credit-time-limit`; Hindi in `hi.toml`.
- **GSTR-3B table 4(D)(2): credit not available because of the time limit or the place of
  supply** (round s91): a purchase line's "ineligible for input
  credit" mark may now say why (blocked, time limit, place of supply). Time-limit and
  place-of-supply credit is no longer in 4(A) and 4(B)(1): it is the 4(D)(2) row, after 4(C), shown
  only when there is some. A purchase charged CGST and SGST whose place of supply is not the State
  of the registration is put there too. Marks with no reason keep their place (4(A) and 4(B)(1)),
  and a saved line without a reason reads and writes as before. A debit note on such a purchase, or
  such a mark on a reverse-charge purchase, is refused naming the voucher. Reversals under
  s.16(2)(b) and (c) and their reclaim are not built. Mock state `gst.gstr3b-d2`; Hindi label in
  `hi.toml`; the command line prints a `4(D)(2)` row.
- **GSTR-1 Table 13 lists the reverse-charge documents** (round s90):
  the recipient's invoices and the payment vouchers issued for reverse-charge purchases are
  listed in Table 13, each in the month it was issued and under its own GSTIN; a withdrawn
  one counts in the total and as cancelled. The section count and the JSON read the same list and
  no other table changes. Debit notes and delivery notes cannot be told from the purchase side or
  given a challan row by the books, so they are not counted: the Table 13 row names them and says
  what to add on the portal.
- **Reverse-charge documents: part payments, a payment against several purchases, withdrawing a
  document** (round s89): a payment voucher is made for each payment
  of a reverse-charge purchase's bill, for the part the payment settled, with the tax on it; the
  payments' tax adds up to the purchase's to the paisa (the tax up to an amount is the head's rate
  of that amount, rounded once; a payment carries the difference). One payment against several
  purchases has a voucher for each. A part payment of a purchase at several rates, an advance, an
  on-account payment and payments adding up to more than the purchase are refused, naming the
  payment. The GSTIN is the company's registration in force on the purchase's date; with several
  in force the document is refused. An issued document can be withdrawn with a reason and a date
  (card button, `ledgerly rcm withdraw`): it stays listed, its number is never used again, a new
  one may be issued. A voucher whose payment was deleted stays listed as altered. New command
  `ledgerly rcm status|invoice|payment|withdraw`; mock states `balance-sheet.voucher-rcm-part`,
  `-rcm-payment`, `-rcm-withdraw`; Hindi labels.
- **E-way bill of a delivery note** (round s88): a delivery note
  (goods to a branch, job work, a challan) writes its e-way bill JSON as an outward Delivery
  Challan. The user picks what the goods move for (Others with a short description, For own use,
  Job work, SKD/CKD/Lots, Line sales, Recipient not known, Exhibition or fairs); it is never
  taken from the party. The e-way bill checks refuse a pairing its own matrix does not give.
  A note that posts CGST, SGST or IGST carries the tax the engine works out as for an invoice
  and is refused when the posted tax differs; a note with no tax lines carries the taxable
  value only. Other cases are refused naming the note. The voucher view and `edoc ewb
  --delivery-note` offer it; the note changes neither GSTR-1 nor GSTR-3B.
- **Composition State tax in Gujarat, Telangana and the Andaman and Nicobar Islands** (round s87): the CMP-08 State/UT half of the levy is worked out for these
  three as well as Maharashtra, each from its own rule 7 and its own start date (Gujarat from 1
  July 2020, the others from 1 April 2020); sl.4 (s.10(2A)) is three per cent of all supplies
  there and of taxable supplies in Maharashtra. Any other State or Union territory is refused
  naming it. CMP-08 rows 4 and 5 are said to be entered by hand on the portal.
- **Imported TDS and TCS duty ledgers keep their type of duty** (round s86): a ledger whose
  `TAXTYPE` is `TDS` or `TCS` (display strings from the connector library's enum, read
  2026-12-20) is a TDS or TCS ledger after the file import, the live pull and a pull again, and the
  XML export writes the same tag back, so a duty role can be set on it without first setting its
  type. A type set here is kept under "modify" and on a pull again. The nature of payment and role
  are not imported (no page read shows the values of their tags, a party's deduct flag or a
  nature of goods tag): a note names the ledger and what to set, and the live pull now also asks
  for `TDSRateName` and `IsTDSApplicable` to name them (spellings pending a captured file).
  A voucher with a line typed or imported on a TDS or TCS ledger that has no TDS or TCS details
  opens for alteration with the line as an ordinary one; it was refused, pointing back to the
  day book it was opened from.
- **Notes with exempt, nil-rated or non-GST lines, and months below zero: sources read, still
  refused** (round s85): the GST portal help pages (read 2026-12-20) do not say that Table 8 or
  GSTR-3B table 5 is net of credit or debit notes, and the negative-liability pages depend on
  set-off figures the books do not hold. So those cases stay `Unsupported`; the messages now name
  the note and say what to enter in the portal. No figure changes.
- **Purchase returns in GSTR-3B** (round s84): a debit note to a supplier no longer makes the
  month refuse. Its tax comes off table 4(A)(5) of the month it is dated in (the portal's help
  fills 4A(5) on a net basis from GSTR-2B, supplier credit notes taken off). Whether the credit
  was eligible comes from the purchase the note corrects, found by the supplier's invoice number
  in the note's reference: eligible credit leaves the claimable figure, and blocked or marked
  credit leaves 4(B)(1) too, so it is not reversed after being returned. The set-off follows. A
  return of a reverse-charge purchase, of a composition or unregistered supplier's purchase, a
  note with an exempt or nil-rated line, a purchase that is not found, and a month where the
  returns take a head of 4(A)(5) below zero are refused by name. The 180-day (Rule 37) working
  refuses an invoice that a debit note names, rather than count it unpaid in full.
- **GSTR-1 against GSTR-3B 3.1(a)** (round s84): deemed exports and their notes are in table 3.1(a),
  as the portal's help has it (GSTR-1 table 6C), so the comparison no longer refuses them; SEZ
  invoices still belong to 3.1(b) and still refuse it.
- **Time limit of a credit note in GSTR-3B** (round s84): a credit note on an invoice of an earlier
  financial year (every April return of a March sale) now reduces the month's tax when it is dated
  on or before the thirtieth day of November that follows the end of the invoice's year (CGST Act
  s.34(2) as Finance Act 2022 s.102 substitutes it from 1 October 2022), and the month refuses,
  naming the note and the day, when it is dated after. A note that says neither its invoice number
  nor the invoice's date is refused, saying to enter them. The day the annual return was
  furnished, which would make the limit earlier, is not recorded; a note dated before 1 October
  2022 across a year end is refused. Since round s110 the day the note's return is furnished
  decides, so a note of November is too late, and the annual return's day can be recorded.
- **Ordinary credit notes in GSTR-3B** (round s83): a credit note (a sales return or price cut)
  no longer makes the whole month refuse. Its taxable value and tax come off table 3.1(a), and off
  the table 3.2 row of its recipient and place of supply for an inter-State note to an
  unregistered or composition buyer, but only when GSTR-1 places the note too, so the two returns
  agree; otherwise the month names the note and what to fix. The GSTR-1 comparison with 3.1(a) is
  net of notes, and GSTR-9 and the set-off follow. A figure that notes would take below zero and a
  note with a nil-rated or exempt line are still refused by name.
- **Credit notes on SEZ and export supplies in GSTR-1 and GSTR-3B** (round s82): a credit note
  that names the invoice it corrects (its reference) is now placed with that invoice's nature.
  A note on a supply to an SEZ unit is a note to a registered recipient of type SEZ with or
  without payment; a note on an export is a note to an unregistered recipient of type exports
  with or without payment. Its taxable value and IGST come off the HSN summary, and off table
  3.1(b) of the GSTR-3B working, which until now refused every credit note. A note with no
  usable reference, or of another nature than its invoice, is listed with what to enter.
- **GST details of stock items in the spreadsheet import** (round s81): a stock items template can
  map HSN or SAC, taxability, rate, applicable-from date and reverse charge, so imported items
  can be invoiced with tax at once. A row with a taxability and no date, a taxable row with no
  rate or a rate on a row that is not taxable is an exception naming the problem. The preview of a
  ledgers or stock items sheet lists the GST values each ready row would set, when the template
  maps GST columns. Saved templates still load.
- **GST details in the XML export and the spreadsheet import** (round s80): the export now writes
  units, stock groups, godowns and stock items, and a ledger's GST classification and an item's
  HSN or SAC and dated rates (with the reverse-charge mark and a ledger's nature of transaction),
  so a company exported and imported again keeps its rates and codes. A classification or rate
  history that is not taxable at a rate, an item in batches or valued at standard cost, and the
  like are listed by name. A ledger row of a spreadsheet can carry taxability, rate, HSN or SAC,
  nature and reverse charge; a bad value is an exception on that row. Saved templates still load.
- **Imported vouchers keep their place of supply** (round s79): the place of supply, supplier
  invoice number, its date and the reverse-charge mark are read from an XML file and a live pull,
  so an imported sale whose tax agrees is counted in GSTR-1 and GSTR-3B. A State name that is not
  an Indian State leaves the field empty with a note. A pull again keeps what was set here. The
  export writes the four fields back and no longer lists them as left out.
- **Imported tax ledgers keep their type** (round s78): CGST, SGST, UTGST, IGST and cess ledgers
  from a masters file or a live pull keep their head and rate, so invoices can use them at once,
  and the export writes them back. A voucher whose tax differs from this program's figure is
  imported as the file has it and named in the import report and the GST returns.
- **Separate input and output tax ledgers** (round s77): an invoice asks which ledger takes each
  tax when the company keeps several, such as Input CGST and Output CGST or one per rate, and an
  altered invoice keeps the ledgers it was saved with. Such invoices were refused before.
- **Reverse-charge tax in the books** (round s76): Alt+J on a new journal shows the month's
  reverse-charge tax and fills the entry that raises it with its input credit; Ctrl+F on a new
  payment shows what is still due and fills its payment. A month is not raised or paid twice.
- **Purchases from suppliers who charge no GST** (round s75): a bill from a composition dealer or an
  unregistered shop is saved without tax, the screen says why, and GSTR-3B gives no credit for it
  and shows the composition dealer's value in table 5. A bill that may be under reverse charge is
  still asked about, not assumed.
- **Sales to UIN holders** (round s74), such as embassies and UN bodies: a party ledger holds the
  UIN, the sale is reported under it in GSTR-1 and GSTR-3B, the invoice prints it, and a UIN in an
  imported masters file is kept.
- **The 180-day reversal in GSTR-3B** (round s73): table 4(B)(2) holds the credit Rule 37 reverses
  in the return, and 4(C) and the tax payable in cash are worked out after it. When a bill cannot be
  worked out no total is given and the return says why.
- **Credit re-availed after paying a supplier late** (round s72): the unpaid bills screen shows, for
  each payment made after the 180th day, the credit Rule 37(2) gives back, the earliest return that
  can carry it, and what stays reversed.
- **Self-invoice and payment voucher of a reverse-charge purchase** (round s71): the saved
  purchase shows which are due and issues them (Alt+I, Alt+Y) with a serial number unique for the
  financial year. The number and dates are kept, and the same document opens again for printing.
- **Payment answers on GSTR-3B** (round s70): Alt+Y asks for the electronic credit ledger's balance
  at the start of the month and the exceptions of Rule 86B (one per cent of the output tax in cash,
  for a month over ₹50 lakh of taxable sales). They are kept in the company file; table 6.1 and
  Home's GST cash payable use them, and 6.1 shows what is left in the ledger.
- **GST engine work without screens yet** (round s68): the set-off takes the electronic credit
  ledger's opening balance and applies Rule 86B with its exceptions as answers; credit re-availed
  under Rule 37(2) and the yearly recomputation of Rule 42(2) are worked out; the self-invoice
  (Rule 46) and payment voucher (Rule 52) of a reverse-charge purchase can be printed through the
  API.
- **TCS on a sale to a buyer outside India** (round s68) now adds the surcharge and the 4% cess; it
  was collected at the section's rate alone. The sale is refused until the buyer's surcharge
  answer for the year is recorded, on the buyer's TCS role form or with `ledgerly tds`. Save
  earlier sales to such buyers again to correct them.
- **Deemed exports** (round s67): a sales ledger's nature of transaction can be Deemed Exports
  Taxable or Intrastate Deemed Exports Taxable; a sale through it to a regular registered buyer
  is a deemed export (GSTR-1 B2B type Deemed Exp). The import reads both natures.
- **Last year of the step-by-step import** (round s67): books that begin before the current
  financial year can end a step-by-step import at an earlier year's 31 March, chosen with Left
  and Right on the choose step; vouchers after it are left out.
- **Exports of services** (round s67): a service sold to a buyer outside India is an export of
  services when the sale says its place of supply under IGST Act s.13 is outside India ("Service
  place of supply" on the sales invoice). It is zero-rated like an export of goods, with IGST or
  under LUT as the sales ledger's Exports nature says, and goes to GSTR-1 table 6A and the
  e-invoice (EXPWP or EXPWOP) without a shipping bill. Left blank or In India, the sale is refused
  with the reason.
- **GSTR-3B payment of tax with reverse-charge purchases** (round s66): a month with purchases
  under reverse charge now shows table 6.1. Their tax (3.1(d)) is a row of its own, paid in cash
  only, and their credit (4(A)(3)) is used with the credit accepted in IMS. Reverse-charge records
  in the 2B file are not part of IMS and are left out of the accepted and no-action credit. The
  Home tile's GST cash payable includes it.
- **Reverse charge from 22 August 2017 to 30 September 2019** (round s66): the classes in force on
  each date (GTA, legal, arbitral tribunal, sponsorship, security from 1.1.2019 and the notified
  goods). Before 1.2.2019 a purchase from an unregistered supplier that no class lists is refused
  with its reason; earlier dates stay refused.

- **Statement file of a Government office in Forms 140 and 143** (round s66), as Form 144's: the
  category, State, ministry and AIN, and a book adjustment's Form 24G receipt and DDO serial
  numbers. Form 138 of a Government office is still refused.

- **The statement file of a Government office** (round s62), Forms 26Q, 27Q, 27EQ and 144: the
  TDS and TCS details record its category, State, ministry, PAO and DDO codes and registration
  numbers and AIN, and an office that deposits by book entry enters its transfer voucher's
  Form 24G receipt number and DDO serial number on the challan form. The file writes the
  Government fields of the batch header and the transfer voucher as the Protean formats say,
  and refuses what the category needs and lacks. `ledgerly tds deductor` takes
  `--government-category`, `--government-state`, `--ministry`, `--ministry-other`,
  `--pao-code`, `--pao-registration`, `--ddo-code`, `--ddo-registration` and `--ain`.
- **TDS for financial year 2023-24** (round s60). Deductions on payments to residents dated
  1 April 2023 to 31 March 2024 are worked out for every nature (contractors, commission,
  professional and technical fees, director's fees, business perquisites, virtual digital assets,
  purchase of goods and interest), with the no-PAN and non-filer rates and the deposit dates, each
  from the Act's 2023 text. TCS, TDS to non-residents and the quarterly statements for 2023-24 are
  still refused, with the reason.
- **TCS for financial year 2023-24** (round s61). Sales of liquor, tendu leaves, timber, other
  forest produce, scrap and minerals, parking lot, toll plaza and mine leases, and receipts on the
  sale of goods above Rs 50 lakh, dated 1 April 2023 to 31 March 2024, collect at the rates of
  s.206C as it stood in 2023, with the no-PAN and specified-person rates and the deposit dates.
  Other forest produce now collects 2.5% in 2024-25 too (s.206C(1)(v), refused before).
- **TDS to non-residents for financial year 2023-24** (round s61). Sums to a party outside India
  dated 1 April 2023 to 31 March 2024 are deducted at the Finance Act 2023 rates (a foreign
  company's other income 40%), with surcharge and cess, and the Form 27Q return lists them.
- **Deposit due date of a Government office** (round s61). The TDS and TCS details ask a
  Government office whether it deposits with an income-tax challan or without one (by book
  entry); without one the tax is due the same day, with one seven days after the month, March
  included (r.30(1), r.37CA(1), r.218(1)). Command: `ledgerly tds deductor --government-challan`.
- **Quarterly statements for financial year 2023-24** (round s61). The Form 26Q and Form 27EQ
  returns and statement files of a 2023-24 quarter are built: Protean's file formats (26Q version
  7.8, 27EQ version 6.9) take any year from 2007-08, and the codes a 2023-24 row takes (remarks U
  and I, the collectee's opting out of the new regime) apply to it.
- **Specified person in 2023-24 on the role form** (rounds s60, s61). A deductee's (s.206AB) or
  buyer's (s.206CCA) answer for 2023-24 is asked apart from 2024-25 and read only by 2023-24
  entries.

- **Alter a saved voucher allocated to several cost categories** (round s33). Its cost parts open
  with their categories, shown beside each part; typed again, each keeps its category.
- **Alter a saved voucher in a foreign currency** (round s33). Its foreign amounts open as they
  are typed, `$500 @ 82`, on their lines and bills; type a new amount or rate and Ctrl+A saves it
  under the same number.
- **Alter a saved voucher with TDS or TCS** (round s33). Enter opens it on the entry screen as it
  was typed, without the duty lines saving added; the TDS card shows the tax worked out again with
  the voucher's own saved amount left out of the year, and Ctrl+A saves it under the same number.
  A voucher whose tax was paid, or that a later voucher to the party counted, opens for display
  with the reason.
- **Alter a posted payroll voucher** (round s33). Enter on a payroll voucher opens it for
  alteration: its voucher date, payroll ledger and narration change, and the engine works the pay
  out again for the same process, month and employees; Ctrl+A saves it under the same number. A
  voucher another posted payroll voucher was worked from, or whose pay the engine no longer gives
  for its stored inputs, is refused with the reason.
- **Alter a cash sale** (round s33). A sale whose value was received in Cash, with the buyer as its
  party, opens on the invoice screen for alteration like any other invoice; the value stays on
  Cash, the tax is worked out again from the buyer.
- **Alter a saved stock voucher** (round s33). Enter on a stock journal, delivery, receipt or
  rejection note, sales or purchase order, or physical stock voucher opens it on its own screen
  for alteration; Ctrl+A saves it under the same number. A voucher the screen cannot hold exactly
  (a line spread over two godowns, a manufacturing journal) opens for display with the reason.
- **Alter a saved invoice** (round s33). Enter on a sales, purchase, credit or debit note
  invoice in the day book or a report opens it on the invoice screen for alteration, in its own
  mode; the tax is worked out again and Ctrl+A saves it under the same number. An invoice whose
  stored lines are not what the engine works out for the same entries is refused with the reason.
- **Retain or remove the bank date** (round s32). Saving an altered payment, receipt or contra
  whose reconciled bank line changed amount, ledger or instrument number asks first: R removes
  the bank date (the voucher shows unreconciled again), A retains it, Esc goes back.
- **Ledger Break-up in the app** (round s32). The palette lists "Ledger Break-up: name" for each
  ledger with cost centres; it shows the cost centres that ledger was allocated to.
- **Voucher from a bank line** (round s32). On the bank screen, Alt+C on a statement line the
  books do not have opens a payment (for a withdrawal) or receipt (for a deposit) dated the line's
  date; type the ledger, and Ctrl+A saves it and matches it to the line at once.
- **Check a downloaded file** (round s32). After a check finds a newer release, C on the Updates
  tab picks the downloaded file and says whether its SHA-256 is the release's.
- **Restore an encrypted backup** (round s32). A backup of an encrypted company restores with
  the vault password it was taken with, or the recovery key, on the Backups screen and with
  `ledgerly restore`; the restored file stays encrypted. The command line takes the recovery key
  with `--recovery-key-stdin`.
- **Adjust rule D-02** (round s32). Enter on the comparison of a possible double payment opens
  the rule's settings: how many days apart (1 to 366) and whether the narration must match.
  Saved with the company and listed in the audit trail. The comparison's bank row names the
  statement line a payment was matched to.
- **Export as PDF** (round s32). Ctrl+E on the trial balance, balance sheet, profit and loss,
  day book and a ledger writes a PDF when the file name ends in `.pdf`: the report as it prints.
- **Back up now, Check for updates and Import 2B / IMS JSON in the palette** (round s32). Back up
  now opens Backups and updates and takes the backup; Check for updates opens the Updates tab,
  where U checks; Import 2B / IMS JSON opens the GST returns on the 2B and IMS tab.
- **Not a duplicate** (round s32). In Home's comparison of a possible double payment, Alt+D or
  the "Not a duplicate" button records the answer in the company file; rule D-02 then skips the
  pair, and the audit trail lists the decision.
- **How long a bank match has waited** (round s32). Home and the Review queue say "1 h ago" after
  each bank match, counted from when its statement was imported.
- **Mapping templates for all companies** (round s32). On the spreadsheet import, Save for
  (Alt+S) saves a template for this company or for all companies on this computer; every company
  lists the second kind, and Alt+D deletes from whichever Save for names.
- **Scheduled backups on chosen days and on close** (round s32). A weekly schedule takes days of
  the week (Mon to Sun) and a monthly one dates of the month (1 to 31); closing a company takes
  its backup when one is due, as opening it does.
- **F11 named on setup's Features step** (round s32): "F11 changes this later."
- **Command line sign-in and encrypted files** (round s32). `--user NAME --password-stdin` signs
  in to a secured company and `--vault-password-stdin` opens an encrypted one; passwords are read
  from standard input, never from the command line.
- **Voucher types from a masters file** (round s32). A masters import creates the file's voucher
  types from the type each is made from, so its vouchers then import.
- **Due date or credit days on a bill reference** (round s32). A New Ref or Advance typed in a
  line's bill-wise details takes "30 days" or a due date, saved with the bill.
- **As voucher draws the mock's head** (round s32): the date, the voucher's Reference no., the
  place and the party's GSTIN, with no e-Invoice cell.
- **Port code checked** (round s32). An export's port code longer than six characters is refused
  on the invoice and in the GSTR-1 JSON, as the offline tool refuses it.

- **Skeleton loading** (round s28). Every screen that waits on the books, a report, a list or the
  AI tier now draws grey blocks in the shape of what is coming (a table's header and rows, a
  form's fields, the Home cards) with a soft band sweeping across them every 1.4 seconds, in
  place of the "Reading..." lines and spinners. The blocks hold no figures or words. Each one is
  announced to screen readers as "Loading <screen>", and the colours follow the theme, including
  high contrast.
- **Reduce motion** (round s28). A switch on Backups and updates, Updates tab (key M), and a
  "Reduce motion" command in the palette, keep the loading blocks still. With it on, a screen
  that waits checks for its answer four times a second instead of on every frame. The choice is
  kept in the user's config folder (`reduce-motion.toml`), outside every company file.
- **The company chip while a company opens** (round s28). While the books of a company just
  opened are read, the top bar names it, with its financial year, as read from the company file
  (never from an older entry in the recent list), instead of "No company open". When no name is
  known yet, the chip shows a loading block until the books arrive.
  The AI chip, too, shows a loading block until the new company's AI setting is read, instead
  of the previous company's.
  While a company file opens from the Start list or the setup wizard, the top bar and key bar
  no longer show the previous screen or company: the key bar says "Opening the company" and
  shows only the keys that work while it opens.
- **Stock reports and notes from the command line** (round s27). `ledgerly export stock
  stock-summary | godown-summary | batch-summary` writes the report as CSV or XLSX, with the
  same figures as the screens. `ledgerly stock note` posts a delivery note, receipt note,
  rejection in or rejection out, with a godown, batch, tracking number and order number on each
  line; the engine checks it as it checks a note saved on the screen.
- **Batches on notes, stock journals and physical stock** (round s27). A delivery note, receipt
  note, rejection, stock journal or physical stock line of an item kept in batches asks its
  batch. Goods coming in (a receipt note, a rejection in, a stock journal's Destination) may name
  a new batch number with its dates, created when the voucher is saved; goods going out and
  counts name a batch the books hold. A count's book quantity is the batch's.
- **Inwards and outwards on the Batch Summary** (round s27). Each item and batch shows the
  quantity that came in and went out in the period before its closing quantity.
- **Sub-godowns in the Godown Summary** (round s27). Each sub-godown is listed under its parent,
  the parent's row summing its hierarchy.
- **Budgets and the Budget Variance** (round s26). Budgets have a Name, Under and Period of
  Budget, with lines on groups and ledgers (On Closing Balance or On Nett Transactions) and on
  cost centres (Expenses, Income or Closing Balance). They are kept in the company file as
  audited setting changes. The Budget Variance shows each line's budget, its actuals from the
  books, and the variance (budget less actuals, on the budget's side). A Nett Transactions line
  outside its own period shows as not supported, and so does a cost centre's actuals. There is a
  Budgets screen in the palette (Enter opens the variance), with Hindi strings. Commands:
  `ledgerly budget list | add | set | remove` and `ledgerly export budget-variance`.
- **Budget columns in the Trial Balance and Group Summary** (round s26). F10 (Budget Variance) on
  the Trial Balance opens the List of Budgets; Enter on a budget shows the Trial Balance, for its
  own period and date, with that budget's Budget, Actuals and Budget Variance columns. T on a
  budget in the Budgets screen opens it for the budget's period, and Enter on a group opens its
  Group Summary with the same columns. F10 on the Trial Balance no longer opens the Profit & Loss
  A/c. Where the report's period is not the budget's, a Nett Transactions budget is not set
  against part of the period. Some budget cells show as not shown, and a
  note says why: a group whose budgets are only under it, and the Profit & Loss A/c and the
  opening difference. Command: `ledgerly export budget-variance --trial-balance | --group NAME`.
- **Cash Flow and Funds Flow** (round s26). Cash Flow: the inflow, outflow and nett flow of cash
  and bank for each month, and a month's Cash Flow Summary by group. Funds Flow: the working
  capital before and after each month and its movement, and a month's Funds Flow Summary of
  sources (nett profit, groups whose debit balance fell) and applications. A summary that does
  not balance to the change in working capital, or whose month has no Profit & Loss A/c, shows as
  not supported. Opened from the menu, with Hindi strings. Commands: `ledgerly export analysis
  cash-flow | cash-flow-summary | funds-flow | funds-flow-summary`.
- **Foreign currencies** (round s26). The Currencies screen (palette, "Currencies") creates a
  currency (symbol, formal name, ISO code, decimal places and how amounts are written; every field
  is required), enters its Std, Selling and Buying Rates for a date, and keeps a ledger in a
  currency with its opening balance typed as `$100 @ 80`. A voucher line takes an amount in a
  currency as `$500 @ 82`, worth 500 x 82 in rupees; the rate is always typed. The Unadjusted
  Forex Gain/Loss statement is on the report menu, and the Balance Sheet shows the unadjusted
  gain or loss. Commands: `ledgerly export forex` (the statement, one ledger's statement or
  vouchers, or the receivables and payables in a foreign currency) and `ledgerly forex-adjust`
  (the journal that moves the gain or loss to a forex ledger). On the Currencies screen, Enter
  alters a currency and Alt+D deletes one not in use, Alt+J posts the forex adjustment journal
  and Alt+B breaks a bill-wise party's opening balance into bills, each in a currency at its own
  rate. Alt+V gives the Journal voucher type a class for forex gain/loss
  adjustments; F7 on a Journal type with the class lists the ledgers with a gain or loss on the
  voucher date, Space selects ledgers and Ctrl+A posts the journal for those only, at the amounts
  the engine works out. A ledger's opening in a currency must be at the rate of the day before the books begin.
  An item invoice takes the item's rate as `$10 @ 82`, its bill references in More details
  (Ctrl+I) as `$60 @ 82` each, and its print can show the total in both rupees and the party's
  currency ("Show base & foreign currency for total" in the print card, also from the Day Book).
  The forex receivables and payables open from the report menu, and a ledger's forex statement
  and its vouchers by Enter on the statement's rows.
- **Ratio Analysis** (round s26). The principal groups (working capital, cash, bank, overdraft,
  debtors, creditors, sales, purchases, stock, nett profit and the two turnovers) and the
  principal ratios (current, quick, debt/equity, gross and nett profit %, receivables turnover in
  days, return on investment and on working capital), each with its formula beside it, from the
  Balance Sheet and the Profit & Loss A/c of the same period. A ratio with a zero divisor, and the
  Operating Cost % (no definition of operating cost was found), show as not supported. Opened from the
  menu as Ratio Analysis, with Hindi strings; Enter on a group opens it, on a ratio its statement.
  Command: `ledgerly export analysis ratio-analysis`.
- **Godowns on item invoices.** In a company with more than one godown, Enter on an item line of a
  sales or purchase invoice opens Stock Item Allocations: a godown and a quantity per row, End of
  List on an empty godown, and the line's quantity is their sum. The line keeps one rate; a typed
  line amount is not split across godowns. **Godown summary** (palette, "Godown Summary"): closing
  stock by godown, condensed or detailed (Alt+F1); an item held in more than one godown has no
  value shown in each, since stock is valued per item.
- **Batches on item invoices.** A stock item kept in batches can track the date of manufacturing
  and use expiry dates. Its invoice line opens Stock Item Allocations with the batch (an existing
  one, or a new number with New Number), its dates and the quantity; new batches are created when
  the invoice is saved. **Batch summary** (palette, "Batch Summary"): every item kept in batches
  with the closing quantity of each batch; a batch has no value of its own when its item is in
  more than one batch.
- **TDS and TCS** (card s25). Rule packs for the Income-tax Act 1961 and the Act 2025 with the
  provision cited on each rate; the deduction on a purchase or journal and the collection on a sale
  worked out by the engine (single and yearly thresholds with catch-up, the no-PAN rate, lower
  certificates); statutory payment with its challan; TDS/TCS outstandings and the quarter's
  deductee and challan rows. Commands: `ledgerly tds`.
  **TDS and TCS** screen (palette): outstandings, stat payment with the challan, the quarterly
  return data, and the company's details and ledger roles. A journal, payment or purchase saved
  from the app gets its TDS, and a sale its TCS. Alt+T on a journal shows the engine's TDS working.
  Round s27: the "Company and ledgers" tab lists every ledger and Enter alters its TDS or TCS role
  from lists (keeping its lower-deduction certificates); the deductor type and office are lists.
  A Challans tab (5) reconciles the challan of a stat payment posted without one: the pending
  payments (F8 shows all), Enter opens the challan form with the cheque or demand draft, Alt+R
  saves it. Commands: `ledgerly tds challans`, and `ledgerly tds challan --cheque --cheque-date`.
  Alt+T on a sales invoice shows the engine's TCS working of the sale before it is saved.
  TCS collected under the 1961 Act is due within a week after the month (r.37CA), March included.
  The quarterly statement file for the file validation utility: Forms 26Q and 27EQ for periods
  before tax year 2026-27 and Forms 140 and 143 from it, every field from Protean's published
  file formats. Ctrl+E on the Quarterly return tab asks what the books do not answer and saves
  the file; it is refused, with the reason, while the quarter needs correction. The TDS details
  take the contact details the file needs (branch, e-mail, phone, and the responsible person's
  PAN, address, state, PIN code, e-mail and mobile). Commands: `ledgerly tds statement`, and
  `ledgerly tds deductor --branch --email --responsible-pan ...`.
  New natures of payment: benefits or perquisites (194R / 393(1) Sl. 8(iv)), virtual digital
  assets (194S / Sl. 8(vi)), purchase of goods (194Q / Sl. 8(ii), on the year's purchases above
  Rs 50 lakh, by a buyer) and interest other than interest on securities (194A for 2024-25 and
  2025-26, Sl. 5(ii) and 5(iii) for tax year 2026-27), with the bank and senior-citizen limits.
  The details form asks whether the company is a buyer this financial year and whether it is a
  bank, co-operative bank or post office; a deductee's role takes its date of birth.
  `ledgerly tds deductor --buyer-year 2026 --buyer yes|no --bank yes|no`, `ledgerly tds ledger
  --age 1950-06-15|not_individual|not_recorded`.
  TCS at receipt on the sale of goods (206C(1H)) for receipts from 1-4-2024 to 31-3-2025: a
  receipt from a buyer whose role collects it takes 0.1% of the year's receipts above Rs 50 lakh
  (1% without PAN) on the TCS duty ledger, and the bank line takes the tax; the TCS details ask
  whether the company is a seller that year. Form 27EQ collection code R. `ledgerly tds deductor
  --tax tcs --seller-year 2024 --seller yes|no`, `ledgerly tds ledger --sale-of-goods
  collect|buyer_deducts_tds|not_applicable`. A buyer that is a specified person under s.206CCA
  that year pays the higher of twice the rate or 5% (remark I on the 27EQ row); the answer is
  required for each year, `ledgerly tds ledger --non-filer-year 2024 --non-filer yes|no`, or
  "Specified person in 2024-25" on the app's role form. The same applies to TCS on sales under 206C(1), and to TDS from a deductee that is a
  specified person under s.206AB (the higher of twice the rate or 5%, remark U on the 26Q row):
  both before 1-4-2025, with the deductee's answer given the same way. A lower-collection
  certificate no longer lowers TCS on a receipt before 1-10-2024, when s.206C(9) first covered
  s.206C(1H): such a receipt is refused. TDS for a deductee whose address is outside India is
  worked under s.195 (s.393(2) Table Sl. 17 from 1-4-2026) for other income: 30%, or 35% for a
  foreign company, plus 4% cess, once the party's answers are given (`ledgerly tds ledger
  --non-resident-income other-income --treaty-claimed no --within-surcharge-threshold yes`, or
  the app's role form); a treaty rate, surcharge and a payee without a PAN are refused, and so is
  so is a 2024-25 specified person under s.206AB. The voucher's TDS card shows the kind of
  income, income-tax, surcharge and cess; a party whose country is not on the country list is
  refused. Such deductions go in Form 27Q (Form 144 from tax year 2026-27), never in Form 26Q or
  Form 140: `ledgerly tds return --non-resident`, `ledgerly tds statement --non-resident
  --deductees-confirmed --challan-split PAYMENT=TAX,SURCHARGE,CESS`, and N on the TDS screen's
  quarterly return tab, where Ctrl+E asks that the opting-out answers are given for every
  deductee and, for Form 27Q, each challan's income-tax, surcharge and cess as the challan shows
  them. The Form 27Q and Form 144 files are then refused for their "Rate at which Tax
  Deducted" field (DD field 26, Form 144 field 28): no source read says whether surcharge and
  cess are in it, so no file is written with a guessed rate.
- **Payroll** (card s26).
  - New crate `ledgerly-payroll` with these masters: employee groups, employees, attendance and production types, pay heads (flat rate, on attendance, on production, computed with slabs, user defined, statutory) and salary details.
  - Attendance vouchers, and payroll vouchers filled by auto-fill for salary and for the PF, ESI and NPS contributions.
  - Rule packs, each rate citing its source:
    - PF, EPS, EDLI and admin charges, with the Rs 25,000 wage ceiling from 17-09-2026;
    - ESI under rule 51 of the 2026 rules;
    - professional tax for Maharashtra, Gujarat and West Bengal;
    - income tax on salary under the Income-tax Act 2025, spread over the months left.
  - Reports from the posted payroll vouchers: pay slip, pay sheet, attendance sheet, payroll statement, the PF, ESI and professional tax statements, Form 24Q rows and Form 16 data (for a completed year).
  - Commands: `ledgerly payroll`.
  - **Payroll** screen (palette) with seven tabs: pay sheet, pay slip, attendance, process (Ctrl+A posts the engine's draft of salary or of the PF, ESI or NPS contribution for the month after the last posted salary, or for a group not yet paid in the open month; its From and To can be typed, and the engine refuses a period that is not one calendar month), PF, ESI and PT, income tax, and masters.
  - The masters tab lists, creates (Alt+C), alters (Ctrl+Enter) and deletes (Alt+D, after Y) the units (work), employee groups and attendance/production types; the palette rows "Create employee group", "Create attendance/production type" and "Create unit (work)" open its forms. The API refuses to delete a master in use and says what uses it. Units of work are new masters (`ledgerly payroll put --kind unit`), and a production type's unit must be a recorded unit.
  - The payroll settings are the masters tab's first kind (Ctrl+Enter alters them), and Ctrl+Enter on a company without them records them: the PF rate, the PF company code, account group code and security code, the ESI company code and branch office, the NPS corporate registration and branch office numbers, and the professional tax registration. The income tax section shows the company's TDS details read-only. Settings stored before these numbers existed still read.
  - The TDS details also record the help's TAN registration number, income tax circle/ward and the person responsible's son/daughter of (TDS and TCS screen in the help's order, `ledgerly tds deductor --tan-registration --circle-ward --responsible-parent`; details stored before read them empty), the API refuses a responsible person's PAN of the wrong shape, and the payroll settings' income tax section shows these three with the branch/division and PAN.
  - Round s26 cp8: the company features "Maintain Payroll" and "Enable Payroll Statutory" (F11 on the payroll screen, each Yes or No, Ctrl+A saves; help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/, read 2026-11-30) are stored in the company file (`Api::set_payroll_features`); a company stored before them reads both as Yes. With payroll off the payroll screen says payroll is not maintained, and the API refuses payroll and attendance vouchers, attendance auto-fill and payroll drafts with a reason; every master and voucher is kept. With statutory off the settings and the statutory pay types are not offered, the API refuses a statutory pay head, the PF, ESI and NPS contribution drafts and the PF, ESI, professional tax, Form 24Q and Form 16 reports, and a salary is worked without the PF rate. Statutory is not turned off while a pay head has a statutory pay type; the refusal names them.
  - The employees are the masters tab's fifth kind, listed by name with their group, number, designation and date of joining. Alt+C creates one and Ctrl+Enter alters one, with the help's sections: general information, bank details, statutory details (PAN or PANAPPLIED, PANINVALID, PANNOTAVBL, Aadhaar, UAN, PF and EPS numbers, ESI number and dispensary, PRAN, tax regime), and the separation dates. Under, gender, the tax regime, the professional tax state and the yes/no choices are picked from lists. The API's refusal, such as a PAN that is not one, is shown on the form. An alter keeps the previous employment, which the form does not show.
  - The pay heads are the masters tab's sixth kind, listed by name with their pay head type, group and calculation type. Alt+C creates one and Ctrl+Enter alters one, with the help's fields in its order (name, pay head type, statutory pay type, professional tax registration number, income type, Under, affect net salary, name to be displayed in payslip, use for gratuity, taxable), then the calculation type and what it asks for: the attendance type, period and per day basis; the production type; or what a computed value is worked on, the formula's pay heads and the slabs with their effective dates. Each choice is picked from a list. The pay head's ledger is created, altered and deleted with it in one audited change, and the API refuses a pay head it cannot work out (such as professional tax on a flat rate) and the delete of one used by salary details, a formula or a posted voucher. A statutory pay head whose rates the law fixes shows the rule pack's statement in place of slabs. The pay slip shows the pay head's name to be displayed in payslip, when one is given.
  - The salary details are the masters tab's seventh kind, one row per revision. Alt+C creates one for an employee group or employee from an Effective From date, Ctrl+Enter alters one and Alt+D deletes one. Each line is a pay head picked from a list, with a Rate where the pay head takes one, and the pay head's Per, pay head type, calculation type and what it is computed on shown read-only; End of List removes a line and Alt+Up/Alt+Down move one. A new revision can copy another owner's latest lines. "Define salary details" on the employee group and employee forms opens the salary details after the save. The API now refuses an order the engine cannot work (a formula's pay heads after it, a PF gross head without a PF Account head before it, a head on the current earnings total after the deductions, the ESI contribution before an earning or employee deduction) and the delete of a revision a posted payroll voucher may have used (`Api::delete_salary_details`).
  - Attendance vouchers are entered on the attendance tab: it lists the period's vouchers, Alt+C creates one (the employee, attendance/production type and value per line, each employee and type picked from a list, then the narration), Ctrl+Enter alters one and Alt+D deletes one. Ctrl+F on a new voucher opens Autofill (voucher date, employee/group, attendance/production type, default value to fill, sort by employee name or number), whose lines replace the voucher's; there is no Autofill in alteration. The palette row "Create attendance voucher" opens a new voucher. The API refuses to alter or delete an attendance voucher a posted payroll voucher's month covers, and says which (`Api::delete_attendance_voucher`), and Autofill can sort by employee number. The Form 24Q statement file is not built.
  - F4 opens a list of the employee groups and All employees (the employees on the pay slip and Form 16, with their numbers), and Alt+F2 a list of the months with a posted salary or an attendance voucher, newest first. Typing filters a list by name; Up, Down and Enter choose; Esc closes it. A month with attendance vouchers and no salary is listed, so its vouchers can be shown and altered before its salary is processed.
  - Alt+C in the employee form's Under list creates an employee group on the fly (help.tallysolutions.com/payroll-create-employees-tally/, read 2026-11-30, says a new group can be created on the fly; Alt+C is Ledgerly's key for it): the group creation opens, Ctrl+A saves the group through the API and goes back to the employee form with the new group as its Under, and Esc goes back to the form untouched. The API's refusal keeps the group form open.
  - Multi Create (Alt+H) on the employee groups and the employees (help.tallysolutions.com/payroll-create-employee-group-master-tally/ and /payroll-create-employees-tally/, read 2026-11-30): "Under employee group" is All Items (each row names its Under) or one group (every row goes under it); the rows are Name of employee group and Under, or Employee name, Under, Date of joining and PAN, with a blank row last for the next. For employees the four choices that change a figure are picked once for every row. Ctrl+A sends every row to the API in one worker action (`Api::create_employee_groups`, `Api::create_employees`, new): the ids come from the API, and a refused row is named with the engine's reason and saves no row. Esc goes back to the list.
- **Stock journal** (Alt+F7, and the API). A stock journal voucher's lines are on the Source or the Destination
  side: a transfer moves stock between godowns or batches and keeps the item's value; consumption
  and production add the produced item at its amount. Entries the stock engine cannot value (a
  quantity lost in transfer, a different amount on each side, production at no value or at last
  purchase cost) are refused with the reason. The Alt+F7 screen has the two sides, each line an
  item, its godown, quantity and rate, with each side's total from the engine.
- **Cheque register** (palette, "Cheque Register"): each bank account's unused cheque leaves and
  its issued cheques by status (Unreconciled, Reconciled, Cancelled, Out of Period). Cheque ranges
  are kept with `ledgerly cheque-range add|list|remove`; `ledgerly export cheque-register` writes
  the register as CSV. `ledgerly cheque-layout set` stores a bank account's cheque layout in mm and
  `ledgerly print-cheque` prints a payment's cheque to PDF from it.
- **Cheque books** (palette, "Cheque books"): set and remove a bank account's cheque ranges, set
  its cheque layout in mm, and print a payment's cheque to PDF, in the app.
- **Delivery and receipt notes, rejections** (the API and `ledgerly stock pending`). A note moves
  stock and no account; an invoice line with the note's tracking number moves no stock again.
  Rejections In and Out return goods against a tracking number. The bills pending list gives, per
  tracking number, the quantity noted, billed and pending, on the sales or the purchase side. For
  an average cost item, a purchase against a receipt note at another rate adds the difference to
  the stock's cost, and a rejection out against it takes its quantity and value off the cost;
  under the other methods a bill at another rate is refused.
  In the app: Alt+F8 Delivery Note, Alt+F9 Receipt Note, Ctrl+F6 Rejection In and Ctrl+F5
  Rejection Out, each line with its Tracking No. (the note's own number; for a rejection, the
  party's numbers pending), godown, quantity and rate, and the engine's total; Sales and Purchase
  bills pending (palette); and a Tracking No. box on a sales or purchase invoice for a party with
  numbers pending, which bills the note. A note line of an item kept in batches is not built.
- **Physical stock** (the API and `ledgerly stock held`). A physical stock voucher posted through
  the API sets the count per item, godown and batch: a count below the books takes the shortage
  out at the item's costing method, and later entries start from the count. A negative count, a
  count above the books (whose value no page gives), and a change that would put a posted count
  above the books are refused. `ledgerly stock held --on` prints the quantity held on a date.
  In the app, Ctrl+F7 Physical Stock: each line an item, its godown and the quantity counted,
  beside the engine's book quantity. An item kept in batches is not counted on the screen yet.
- **Sales and purchase orders** (the API and `ledgerly stock orders`). An order line carries its
  Order No. and Due on date and moves no stock; a delivery note, receipt note or invoice line can
  be against an order of the same party and item. The order outstandings give, per order and
  item, the quantity ordered, done and pending. In the app: Ctrl+F8 Sales Order and Ctrl+F9
  Purchase Order, each line with its Order No., Due on, quantity and rate; an Order No. column on
  a delivery or receipt note for a party with orders pending; an Order No. box on a sales or
  purchase invoice; and Sales and Purchase order outstandings (palette).
- **Pre-closing orders** (the API and `ledgerly stock preclose`). An order line can be closed
  short with a Pre-Close Quantity and a Reason for Pre-Close: pending is the quantity ordered
  less what moved less what was pre-closed, and the outstandings show the Pre-closed quantity,
  the Nett Balance and the reasons. In the app: Space and Alt+W on the order outstandings (Alt+W
  again sets each quantity to its Nett Balance); the Pre-Close Qty and Reason on a delivery note
  line against an order; and Alt+W on a sales or purchase order opened from a report, with the
  Reason and the Closed on date, which pre-closes every line's balance.
- **Price levels and price lists** (the API and `ledgerly stock price`). A stock item carries its
  price lists, each for a price level from an Applicable From date with rates and discounts by
  quantity slab (From, Less Than); a party ledger can hold its default price level. The listed
  rate and discount of a quantity on a date come from the latest list on or before the date; a
  quantity in no slab has no listed price. Overlapping slabs, a level and date given twice, and
  out-of-range rates or discounts are refused. Where no list covers the line, the item's dated
  standard selling price of the date is the rate. In the app: the Price List screen (palette), per
  stock group (or all items), Price Level and Applicable From, prefilled from each item's list of
  that level and date, with From, Less Than, Rate and Disc % rows per item, saved as one change
  (a refusal of any item saves none of them); Pricing level
  applicable on a party ledger, offered from the levels the lists name; the Standard Selling Price
  and Standard Cost rows on an altered stock item (standard cost valuation can now be chosen
  there); and a Price Level box on a sales invoice, taken from the party's
  ledger, whose rate and discount the engine fills on each line left untyped (a typed rate is
  kept). The level is saved on the voucher, shown when the voucher is opened, and kept by an
  alteration, a pull again or an overwriting import.
- **Bills of materials and the manufacturing journal** (the API and `ledgerly stock bom`). A stock
  item carries bills of materials, each a Name of BOM, a Unit of manufacture and lines of
  components, co-products, by-products and scrap with their godown, quantity and Rate (%); a BOM
  that cannot make anything is refused when the item is saved, and an item or godown a BOM names
  cannot be deleted. The BOM fill scales each line to the quantity made. The engine works out a
  manufacturing journal: the Cost of Components at the rates typed, plus any additional cost (a
  value, posted to no ledger), is the Effective Cost; each co-product, by-product or scrap line
  takes its % of Cost Allocation of it and the primary item the rest, at that amount over its
  quantity. A journal whose amounts do not follow its allocations is refused.
  An amount that does not divide into an exact rate over its quantity (1,800.00 over 7) is not
  worked out, and the notice names the item; no page says how such a rate rounds.
- **The Bill of materials screen and the manufacturing journal in the app.** Bill of materials
  (palette) shows a stock item's BOM by its Name of BOM and saves it on the item, with the
  engine's refusal as the notice (named once: "bill of materials: Standard: ..."). On the stock
  journal, Ctrl+H (Use for Manufacturing Journal) asks the Name of Product, Name of BOM, Godown
  and Quantity; the BOM fills the components, their rates and any additional costs are typed, and
  every amount, total and rate shown is the engine's. A journal the engine does not work out shows
  "Not computed" and why. Saving works the journal out again from what is on the screen and posts
  it in the same step.

- **Backups and updates** (Settings). Back up now (Alt+B), a backup folder, a scheduled backup
  (Off, Daily, Weekly or Monthly) that keeps 1 to 366 versions (7 by default) and is taken when you
  open the company and one is due, the backups listed newest first, and restore to a new file after
  the audit chain is checked; a backup with a broken chain is refused. Backup file names never
  collide, even within one second.
- `ledgerly backup <file> [--to] [--if-due] [--list]` and `ledgerly restore <backup> <target>`.
- **Upgrade on open.** A company file made before Cash and Profit & Loss A/c were predefined is
  backed up, then given them, as one change in the audit trail. A hand-made Cash in Cash-in-Hand
  takes the role and keeps its balance. If the backup fails, the file opens as it was.
- **Opt-in update check.** Off by default. It asks only the GitHub releases API of this project,
  offers a release only when its `SHA256SUMS.txt` agrees with GitHub's digest of each file, and
  never downloads or installs anything. `ledgerly check-update [--compare <file>]` does the same.
- Release packaging: a Windows code-signing step (SignPath), skipped until its secrets exist, and
  winget and Chocolatey manifests filled from `SHA256SUMS.txt` (`docs/signing.md`).
- **e-invoice and e-way bill records (offline).** Credit notes as e-invoice JSON (CRN with the
  original invoice in RefDtls). The IRP's answer (IRN, Ack No., Ack Date, signed QR code) is
  recorded from its response file, the bulk result CSV or typed in, as an audited event; the IRN is
  cancelled within 24 hours with a reason. A sales invoice's e-Invoice card shows its status, and an
  invoice altered after its IRN is flagged "Voucher Information Mismatch with QR Code". The
  e-invoice status report, the e-invoicing applicable-from date, and the scope from 1 January 2027
  under Notification 04/2026-Central Tax. E-way bill JSON with Part A and Part B (or EwbDtls inside
  the e-invoice), and records of its number, extension and cancellation. The printed invoice carries
  the IRN, Ack, signed QR code and e-way bill number, and a UPI payment QR code from the company's
  UPI address. Export and SEZ e-invoices (EXPWP, EXPWOP, SEZWP, SEZWOP, with ExpDtls). In the app,
  the e-Invoice card types in an IRN (Alt+S), cancels it (Alt+Q), gives Part B (Alt+B) and cancels
  (Alt+J) or extends (Alt+V) the e-way bill; the e-Invoice screen (from the palette) lists the
  report's sections, records the IRP's bulk result (Ctrl+O) and alters the e-invoicing date and the
  UPI address (Ctrl+Enter). Commands: `ledgerly edoc`.

### Changed

- **Stock values** (round s110): goods returned by customers come back at cost, not
  at the selling price; average cost starts each financial year from last year's closing value;
  goods received free do not set the last purchase cost. An item below zero shows a provisional
  value instead of stopping the Profit & Loss A/c and the Balance Sheet. Past reports change too.
- **The Day Book lists optional, memorandum and reversing journal vouchers** (round s110), leaves them out of the total and says so.
- **A purchase asks for the supplier's bill number and date first** (round s110),
  and the form now draws them first too.
- **Payroll refuses what it cannot work out** (round s110), with the reason: PF and
  ESI when allowances are more than half of all pay, EPS membership from 17 September 2026 that is
  not settled on the employee, a salary or slab revision dated inside the month, attendance or
  production not entered, more days than the month or the employment has, a skipped month, a month
  posted twice, and duplicate PF or ESI numbers.
- **A payroll voucher others rest on stays** (round s110): a salary cannot be
  cancelled or deleted before the contributions, later income tax or tax payment worked from it. A
  posted pay head keeps its type, its ledger is deleted only with it, and recovering more of an
  advance than the books show is refused.
- **The migration check compares what it can** (round s110): one party or ledger
  whose opening balance cannot be worked with is named as not compared, and the rest is compared,
  later years included. The screen, the printout and `check-file` say when a check is not complete.
- **TDS and TCS messages say what can be done** (round s110): how a tax worked by
  hand is saved and what it leaves out, and that tax deducted on a bill since returned is still to
  be paid.
- **Lists and keys** (round s110): a sales or purchase ledger box no longer offers
  cash, bank, party or tax ledgers, and the bar shown while Alt or Ctrl is held names only the keys
  that work on the screen in front.

- **Less memory when a large company opens** (round s66). The log is read in smaller pages and
  the number index is made in parts: a company of 1,000,000 vouchers peaks at 477 to 478 MB
  (10^6 bytes; 455 to 456 MiB), within the 500 MB (10^6 bytes) target, down from 502 to 509 MB.

- **Less memory for large companies** (round s65). A voucher's rarely used fields and a ledger
  line's bank details are held only when present, a voucher's lines take one block, and the
  number index no longer lists every voucher while it is built: a company of 1,000,000 vouchers
  peaks at 502 to 509 MB (10^6 bytes; 479 to 486 MiB), down from 601 to 603 MB (10^6 bytes; 573
  to 575 MiB). The target, 500 MB (10^6 bytes), is not met yet.

- **Less memory when a large company opens** (round s60). Opening no longer holds the postings
  and voucher numbers twice while it sorts them, and a voucher's series, reference and price level
  take less room: a company of 1,000,000 vouchers peaks at about 635 MB (10^6 bytes; about 605 MiB),
  down from 727 MB (10^6 bytes; 693 MiB). The target, 500 MB (10^6 bytes), is not met yet.

- **Less memory for large companies** (round s32). A voucher's GST record, its identity from the
  other program, a line's bank details and the lists most vouchers leave empty (bill and cost
  allocations, inventory lines, additional costs, foreign amounts) are held only when present: a
  company of 1,000,000 vouchers takes 727 MB (10^6 bytes; 693 MiB) at its peak, down from about 1 GB.
  The target, 500 MB (10^6 bytes), is not met yet.

- **One way to show numbers, dates and empty values** (round s29, UX review). A zero balance and an
  empty value show "—"; quantities are grouped like amounts (1,25,000); dates read "1 Dec 2026".
  Clipped table text ends in "…" with the full text on hover, numeric headers line up with their
  figures, and wide windows keep content within 1200 points.
- **Unfinished features are quiet** (round s29). Home shows "—" and "Available in a later version"
  where a figure is not available yet; AI and privacy is one card; TDS and Payroll explain what to
  set up first. The sidebar lists Trial balance, Profit and loss, Stock summary, TDS and Payroll.
  The theme control is a menu. Backups shows when the last backup was taken.
- **Day book shows no mixed total** (round s29, UX review). The total row counts the vouchers and
  shows an amount only when they are all of one voucher type; it no longer adds receipts,
  payments, sales and journals into one figure.
- **Setup says why Continue is disabled** (round s29, UX review). A muted line beside Continue
  names what is missing, and "Choose the state." sits under State.
- **Company setup has five steps** (round s29, UX review). Setup no longer shows a keyboard
  step (keyboard presets are not stored in this release) or an AI step (this release has no AI):
  Start, Company, Features, Backup, Done. The Features step lists only the switches that work; the
  e-Invoice JSON and Multiple currencies rows, which could not be turned on, are gone.
- The setup wizard's backup step now stores its folder with a Daily schedule and 7 versions.

### Fixed

- **Voucher keys** (round s110): F5 (Payment), F6 (Receipt), F8 (Sales) and F10 (Other vouchers)
  open from every screen that does not use the key for a command of its own.
- **Screens and messages** (round s110): a date typed in the period of a report or group report
  replaces the one shown instead of being added after it. On a sales invoice in a small window the
  amounts stay on the page. Alt+C on a godown, group, stock group or unit opens the new master with
  the name already typed. A message that gives a reason ends in one full stop. Every report, and the
  integrity certificate with its notes, is shown in Hindi.
  Marking a bank line that is already in the books says which voucher it is.
- **Choices made while a screen is loading** (round s110): columns, a voucher type or a tab chosen
  on a report are kept. A credit limit being typed is not written over when the books change, and
  another party's open bills no longer appear while the right ones load.
- **Reports on a small window** (round s110): numbers, dates and times are shown whole in the edit
  log, a ledger's vouchers, the registers and the outstanding bills. The edit log leaves out Reason,
  Field, Before and After while they are empty. The MSME dues scroll sideways when they do not fit. A
  ledger's vouchers take the page's width on ordinary windows, with the ledger's card under them, so
  names are no longer cut.
- **Migration check** (round s110): a group with both a debit and a credit in the other program's
  Trial Balance is compared on each side. A ledger with both is listed as not compared, with the
  reason. The net profit of a later year is compared when the books have Profit & Loss A/c.
- **Reports of a second financial year** (round s110): the Trial Balance, group
  summary and ledger reports no longer count earlier years' income and expense. Those ledgers start
  each year at nil, and the profit or loss is brought forward in Profit & Loss A/c, whose vouchers
  can now be opened. When last year's closing stock has no value, only the figures that need it are
  refused.
- **Profit & Loss A/c, Balance Sheet and Trial Balance** (round s110): memorandum
  and reversing journal vouchers are no longer counted in the profit. The Balance Sheet works when
  stock items have opening stock, and the Trial Balance shows it. Opening stock on both a ledger and
  an item is refused, because it was counted twice. Monthly columns, funds flow and profit work for
  a year in which the books begin.
- **Bills and outstandings** (round s110): amounts on account are shown and counted
  in the total; a receipt dated before its bill no longer stops the bill reports; foreign-currency
  outstandings leave out parties with nothing open; Home's overdue figures are not held back by
  entries that are not in the books. An opening bill that a voucher settles cannot be renamed,
  removed or made too small, and keeps its due date. A bill date typed without its year is read as
  past.
- **GSTR-3B** (round s110): an invoice whose saved tax no longer fits its item or
  party is named instead of counted with a new figure; a credit note dated in November against an
  invoice of the year before no longer reduces tax; a supplier's credit note with an invoice's
  number is counted as itself in the payment; a purchase ledger posted in several lines is added up;
  and a plain Purchases ledger takes the GST details of its items.
- **GSTR-1** (round s110): a month with credit notes has its JSON, with Table 12 net
  of credit and debit notes; a row below zero is shown and the JSON refused. Cash sales are placed
  in Table 7 or 5. A sale kept in an unmarked debit note or a journal is named instead of left out.
  Table 13 shows numbers with a suffix as one series. An invoice in a filed return cannot be moved
  to another period. Messages give voucher numbers, ledger names and rupees.
- **Cash sales to registered buyers** (round s110): an imported cash sale whose
  source names a registered buyer is held back from GSTR-1, GSTR-9 and GSTR-3B table 3.2 until its
  party is that buyer.
- **Place of supply** (round s110): choosing another customer no longer keeps the
  place typed for the last one, which could charge the wrong tax. A place filled in for you follows
  the date when a customer has moved State.
- **Tax on invoices and notes** (round s110): credit notes, debit notes and late
  purchases use the rate of the original bill when its date is given. An invoice with several rates
  is no longer refused over a rounding of one paisa. An earlier invoice can be altered after a
  customer's credit days change. An invoice names the tax ledgers the books do not have and offers
  to make them, and says when a party's registration is not set; Ctrl+Enter opens the ledger.
- **Printing** (round s110): credit notes print. Exempt sales print as a bill of
  supply, and taxed and exempt goods to an unregistered buyer as an invoice-cum-bill of supply; to a
  registered buyer that mix is refused. Export sales with several HSN codes print. A cash sale
  prints, and needs the buyer's address from Rs 50,000 of taxable value. A sale with no tax line
  that cannot be worked out is refused instead of printed at 0%. A challan's tax follows the party's
  State on its date.
- **E-invoices and e-way bills** (round s110): a debit note on a customer gets an
  e-invoice only when GSTR-1 places it, and a number used in two years is refused until the
  reference date says which. The mark "raised on a customer" cannot be cleared while the IRN is
  active. Optional vouchers get neither an e-invoice nor an e-way bill.
- **Debit notes raised on a customer** (round s110) keep that mark when the books
  are pulled again or a file overwrites them.
- **TDS and TCS figures** (round s110): changing a ledger's nature of payment no
  longer moves its old bills. A bill smaller than its tax can be saved. A party's PAN is read from
  its GSTIN, so the rate for no PAN is not applied to it. Tax is checked on vouchers made from bank
  lines and AI drafts. TCS on buyers abroad counts the year's sales without the tax. Someone born on
  1 April is a senior citizen from the day before the birthday.
- **TDS payments and statements** (round s110): interest and fee reach the Form 26Q,
  27Q and 27EQ challan records; one payment cannot mix two financial years; duplicating a payment no
  longer counts its challan twice; a bill whose tax a later bill deducted cannot be cancelled first;
  certificates of other periods are kept; a hand-entered deduction for a party abroad is named in
  Form 27Q or 144. Outstandings show pending salary tax.
- **Payroll figures** (round s110): the employer's EPF, EPS, EDLI and admin charges
  for September 2026 on wages above Rs 15,000 were too low. ESI cover and the Rs 176 daily wage are
  judged on the full monthly rate. West Bengal professional tax is refused from October 2026. Income
  tax is not estimated past a leaving date or from a part month's pay, and an employee born on 1
  April gets the right slab. An earning that does not affect net salary is no longer in the net, and
  a member born on 29 February is no longer taken for 58.
- **Form 16 and pay slips** (round s110): Form 16 follows voucher dates and refuses
  a missing month, or an employer's NPS contribution it cannot hold. Pay slips list pay heads paid
  only earlier in the year. Payroll commands accept ISO dates in JSON.
- **Bank reconciliation** (round s110): a line that two overlapping statements both
  list is shown as in the books, and a second voucher needs a clear answer. Statements written
  newest line first are accepted when the running balance proves the order, and Excel statements in
  the generic layout import. An imported voucher can be matched without bank details, and a match
  dates only the statement's own bank. The two balance tiles are on the statement's closing date.
- **Importing twice** (round s110): the app's own export, or a sheet without voucher
  numbers, no longer doubles the books in silence. Vouchers that look like repeats are named and
  left out, and Alt+B brings them in. Invoices and notes keep their numbers, and every changed
  number is listed. The result stays after you leave the screen and has a tick only when nothing was
  refused, left out or renumbered.
- **Imported vouchers and masters** (round s110): a debit note raised on a customer
  comes in as one; items on one ledger post one line; an imported voucher can be altered when its
  extra tags carry no fact. A bill reference that cannot be applied, a unit with no GST code, a bank
  ledger with no details, an opening balance left out and an address not taken are named. An item's
  old GST rate does not run on past an exemption.
- **Importing again keeps your work** (round s110): bank dates, input credit marks,
  GSTINs, opening stock and tax workings entered here stay, and the checks of the voucher screen
  apply. A pull does not cancel a voucher that an active IRN, a paid challan or a bank match holds.
  One refused voucher no longer ends a file import, and an import that stops says what it saved. The
  XML export lists what it leaves out, and a failed one keeps the earlier files.
- **Details of a deleted ledger or voucher** (round s110): a new or imported one no
  longer takes over what was kept for it, such as a transporter's declaration, MSME details, an
  e-way bill or a "not a duplicate" answer.
- **Duplicate** (round s110): a bill with TDS or TCS can be duplicated, and the copy
  starts without the first one's days of supply, acceptance and payment. Tax payments, payroll and
  other vouchers drawn from others are refused with the reason.
- **A voucher worked out on old books is not saved unseen** (round s110): when
  another program, window or computer changed what its figures rest on, the save is held once and
  says what changed. What you typed stays.
- **Two users changing the same thing** (round s110): a master, the company details,
  a price list, credit limit, budget, payroll master or setting is not saved over a change another
  user made after you opened it. The screen says to open it again.
- **Company files** (round s110): two programs saving one encrypted company at the
  same moment can no longer lose a change; the second is told that the file is in use. This is not
  shown to be safe over a network folder. A read-only backup restores to a company that can be
  written, a restore is refused beside another company's leftover change file, and files left by an
  interrupted backup are cleared later. Messages about a damaged, busy or read-only file are in
  plain words.
- **Group companies** (round s110): the Trial Balance adds debits and credits
  separately, so nothing is set off; a group only one member has no longer splits another's rows;
  the Profit & Loss A/c can be exported; a member open in another program is said to be in use, not
  damaged. The report is added up again after a member is saved in the same window.
- **Typed text is not lost** (round s110): Esc asks first in bills of materials,
  price lists, budgets, currencies, TDS, payroll, GSTR-3B answers and invoice printing, also for
  text from an input method. Ctrl+A no longer saves a voucher while "Discard this voucher?" is
  showing, forms keep the keyboard when a message comes or goes, and Alt with a letter no longer
  types the letter. Changing the ledger of a voucher line clears the details of the old one.
- **Small windows and Hindi** (round s110): balances, amounts and buttons stay whole
  at 1024 by 700; very wide tables scroll sideways. The language you choose is kept after a restart,
  "invoice" has one Hindi word, and many messages that were still in English are translated. A
  voucher with no number says so instead of showing an internal number. Companies with the same name
  show their file names.
- **Rule 42** (round s110) works out a month without sales when there is no shared
  credit.
- **GSTINs from the keyboard, and Hindi messages** (round s110): Alt+F3 chooses the
  company's GSTIN on a voucher and on the GST screen. Company details opens its other screens with
  Alt+S, Alt+I and Alt+N. The reasons a save or report is refused were in English when the app was
  in Hindi.
- **Speed after a physical count** (round s110): saving a stock voucher no longer
  reads the whole file again.
- **Linux package** (round s110): it asks for the libraries the app loads, and the
  app names a missing one instead of stopping without a word.
- **Command line** (round s110): a name that fits two names differing only in
  capitals, or a cost centre name in two categories, is refused instead of taking the first
  (`budget set --category` says which).
- **A stock item valued by FIFO beside any other item that moves** (round s101): its value was refused, and with it the Profit & Loss A/c and the Balance Sheet, because
  the movements of the other items were passed to it.
- **A spreadsheet heading in capitals** such as `HSN` or `GST` typed as a column was read as a
  column letter far to the right, so its values came in blank without a word. The heading is now
  the column. Three capital letters that are no heading, and capitals that name two columns, are
  refused.
- **A 2B record under reverse charge takes no IMS action** (round s66). Reverse-charge records are
  not part of IMS, but the 2B and IMS tab offered Accept, Reject and Pending on one and counted it
  as having no action, on the tab and on Home. The row is now compared with the books as before,
  shows "Reverse charge: not part of IMS", offers no action and is not counted.
- **A TCS statement never files a buyer outside India as resident** (round s63). Every Form 27EQ
  and Form 143 row was written as resident; a buyer whose address names another country is now
  refused with its name, because the file then asks whether it has a permanent establishment in
  India, which is not recorded. A country not on the list is refused too.
- **TCS at the s.206CCA rate is refused for a buyer outside India** (round s63): s.206CCA(3)
  leaves out a non-resident without a permanent establishment in India, which is not recorded.
  The role form's hint says so.
- **Screen readers hear each list of the TDS role form as one group named by its caption**
  (round s62), so the four lists that share "No" and "Yes" are told apart; the capture tool
  uses the same names to click an option inside its list (`tds.role-specified` is captured).
  The stat payment captures type the transaction type before posting, as the screen now asks.
- **The 180 days of Rule 37 are counted from the day after the invoice** (round s32), as the
  General Clauses Act s.9 reads "from": a payment on the 180th day is in time, and every invoice
  now gets its reversal period instead of some being unsupported.
- **Locked vouchers open for display** (round s32). Enter on a voucher inside the locked period
  shows it for display, and the Audit card says the books are locked to that date, instead of
  opening an alteration that cannot be saved.
- **Bill-wise details of an altered voucher** (round s32). The bills listed when altering a
  payment, receipt or journal count the bills without that voucher, so a bill it settled shows
  what it settled open again.
- **A saved voucher can be corrected** (round s32). Enter on a voucher in the day book or a report
  opens a contra, payment, receipt, journal, memorandum or reversing journal on its entry screen
  for alteration; Ctrl+A saves the change to the same voucher, which keeps its type and number.
  Ctrl+Enter opens a voucher for display. Other kinds open for display and say why.
- **Tax payments name how they leave the bank** (round s32). The TDS stat payment and the salary
  tax payment from a bank ledger saved no transaction type, so they could never be matched to a
  bank statement line. Their forms now ask the transaction type (cheque, NEFT, RTGS, IMPS, UPI,
  card or other), Inst No. and Inst date, and nothing is drafted until the type is typed;
  `ledgerly tds pay` and `ledgerly payroll salary-tax-pay` take `--mode`, `--inst-no` and
  `--inst-date`.
- **The bank screen remembers matches** (round s32). A line confirmed in an earlier session showed
  as pending again when the screen was opened; it now shows as matched.
- **A voucher matched to a bank statement line keeps what the match rests on** (round s32).
  Altering a matched voucher's bank line (its ledger, amount or bank date), or cancelling or
  deleting the voucher, used to go through and leave the reconciliation counting an amount the
  bank never showed. It is now refused, naming the statement line, unless the alteration also
  removes the bank date: then the match is taken back in the same save, and the statement line
  and the voucher are unreconciled again. Other changes, such as the narration, still save.
- **The sample company's bank lines can be matched** (round s32). The five uncleared November
  lines on Saptagiri had no bank details, so accepting their suggestions on the bank screen was
  refused; each now names its instrument (NEFT or other), as the statement shows it. The dollar
  contra and the TDS and salary-tax payments of the other sample companies had the same gap.
- The 1.0.0 notes named backups, cost centres and godowns, and the README named e-way bill JSON,
  ahead of the code. They now say what works and what does not.
- A company without GST could not save a sale or purchase invoice: the invoice screen asked a
  place of supply and then the GST engine, which refused. Such a company now enters item and
  accounting invoices with no place of supply and no tax lines: the party against the sales or
  purchase ledgers (or the particulars), for the value of the lines.
- A company without GST still saw the Place of supply and Party GSTIN boxes, the GSTIN beside the
  supplier, the e-Invoice box and the HSN and GST columns on its invoices. They are no longer drawn,
  and the tax box shows only the invoice total.
- A company without GST could not save a sale or purchase entered As voucher ("Not supported
  yet"). It now saves: the party for the sum of the typed lines against each ledger, with no tax.

### Security

- **Security levels cover more** (round s110): GST workings, payroll, TDS and TCS,
  bank statements, stock positions and voucher printing ask the user's level, on the screens and the
  command line. "Payroll Reports" and "TDS and TCS Reports" can be allowed or denied, and Home says
  which figures are not shown to you.
- **Nothing is read before sign-in** (round s110): salaries, TDS details, budgets,
  bank statements and the assistant's log could be read from a company with security control without
  signing in.
- **Users** (round s110): a user made inactive is cut off at once on other
  computers. Two programs can no longer give two users the same number, which let one password
  replace the other, and a failed password change changes nothing.
- **Wrong passwords from other computers wait** (round s110): after three in a row
  the next try waits 5 seconds, then longer, up to 5 minutes. Signing in on the main computer never
  waits.
- **Damaged or altered files** (round s110) can no longer ask for a huge amount of
  memory at unlock or sign-in.
- **Copies are named** (round s110): after a company is encrypted, the screen lists
  the backups and import files still unencrypted. The sharing screen says that each computer that
  joins receives the whole company, and that a level hides things there only in the program.

## [1.0.0] - 2026-11-26

The first release of Ledgerly for people to use. Early builds that were published under the
version numbers 1.0.0 and 1.0.1 on 24 November 2026 were withdrawn; this release replaces them.
Install this one. The full list of what is in it, and the known gaps, is in
[RELEASE-NOTES.md](RELEASE-NOTES.md).

### What Ledgerly does in this release

- **Companies.** A company is one file on your computer. A setup wizard (company, GST registration,
  features, keyboard, AI choice, backup) creates it; a recent-companies list opens it again; a sample
  company lets you try everything. Financial years, period locks, and an append-only event
  log with a hash chain (`ledgerly verify`). The backup step did not store its choice, and no screen
  or command took a backup.
- **Masters and vouchers.** Ledgers, groups, cost-centre masters (no allocation on vouchers), units,
  stock items, godown masters (item invoices need a company with one godown); sales,
  purchase, payment, receipt, journal, contra, credit note and debit note vouchers, with numbering
  and "as voucher" mode.
- **Item invoices.** Sales and purchase invoices with items, HSN, quantities, rates and the tax the
  engine works out; stock valuation follows.
- **GST returns.** Place of supply and tax on every voucher. GSTR-1 and GSTR-1A as a table per
  section of the return, with correction side cards and a JSON export. GSTR-3B working with the
  set-off of input credit in the order the law gives. GSTR-2B reading and IMS actions, with
  reconciliation against your purchases. e-Invoice JSON export for a sales invoice (Ctrl+E on the
  saved invoice), ready to upload on the portal yourself.
- **Banking.** Bank statement import (CSV, XLSX, MT940), matching, bank reconciliation with a
  Reconciled or Not yet reconciled card, a statement of the lines not yet cleared, and cheques.
- **Reports.** Balance sheet, profit and loss, trial balance, day book, ledger vouchers,
  outstanding bills (overdue days in red), stock and the audit screen, with drill-down to the
  voucher; export to CSV and XLSX.
- **Print and PDF.** Ctrl+P opens a print preview of the pages the print engine laid out (paper,
  copies, page range, first page number), then Save as PDF. Invoices, notes, payment, receipt,
  journal, contra and purchase vouchers, and the reports print with Indian digit grouping.
- **Import.** Read an accounting file exported by another product, or pull a company from one that
  runs on your network, with a reconciliation report.
- **Hindi and English.** Every screen speaks Hindi as well as English; switch the language
  from the command palette (Ctrl+K, Language).
- **Look and keyboard.** Light, dark and high-contrast themes; a keyboard-first design with
  function keys, Alt and Ctrl shortcuts, a command palette (Ctrl+K) and a keyboard map; zoom;
  screen-reader names and Tab order.
- **Command line and MCP server.** `ledgerly verify`, `rebuild-check`, `export gstr1`,
  `conformance`, and `ledgerly mcp` (read tools and draft proposals only).
- **Packages.** Linux (`.tar.gz`, `.deb`), Windows (`.zip`, installer) and macOS (`.dmg`) with a
  `SHA256SUMS.txt` and build provenance you can check with `gh attestation verify`. The Windows
  and macOS packages are not signed with a developer certificate; the README says how to open them.

### Not in this release

- The AI assistant. Every company runs with AI off. The AI and privacy screen and the setup step
  show "On this computer" and "Cloud, with your own key" as disabled, tagged "Not in this release".
  There is no Plain-words entry, "Ask" or bill-photo route in the sidebar, the search box, the
  command palette or the purchase form. A company file saved with an AI tier by an older build
  opens and shows AI off. No model, no reader and no network call for AI is part of this release.
  The MCP server is separate and works.
- Printing straight to a printer. Save as PDF, then print from your PDF viewer.
- GSTR-3B JSON export. The return's working and its set-off are on screen; no file is written.
- e-Invoice upload to the portal. Ledgerly writes the JSON; you upload it.

[Unreleased]: https://github.com/DevanshChoubey/tally-oss/compare/v1.0.0...HEAD
[1.0.0]: https://github.com/DevanshChoubey/tally-oss/releases/tag/v1.0.0
