# Ledgerly (working name) UI mock: notes

`index.html` is a single self-contained file (inline CSS and JS). The only network request is
Google Fonts (Public Sans); offline it falls back to the system UI font. It opens from `file://`.
All companies, parties, GSTINs, invoice numbers and amounts are fictional. GSTIN check digits are
not valid, and the GST rates on items are for illustration only. Real rates come from the item
master and the current rate notifications.

Written on 2026-11-20, before any file in `docs/research/` existed. See "Revisit" below.

## Screens

| Screen | How to reach it | What it shows |
|---|---|---|
| Home | `H`, `Esc` from most screens | KPI tiles (cash and bank, receivables, payables, GST payable for the month), entry points for vouchers, reports and masters, a "needs attention" list (IMS pending, unmatched bank lines, due dates). Each KPI drills into the Balance sheet group or GSTR-3B. |
| Sales invoice | `F8`, `S` | Item-invoice mode on a ruled "ledger sheet". Enter moves field to field. Type-ahead lists for party, place of supply and items accept only existing masters. GST recomputes on every keystroke: CGST+SGST when place of supply is Maharashtra (company state 27), IGST otherwise. Rate-wise tax table, round-off, total, amount in words in the Indian system (lakh, crore). Enter on an empty item row jumps to narration; Enter on narration shows a save confirmation. |
| Payment / Receipt | `F5` / `F6` | Single-entry style: choose the cash or bank account once, then the ledgers. Shows the account balance now and after saving, and flags overdraft. |
| Balance sheet | `B` | Vertical (Schedule III style) layout. Drill path: group, sub-group, ledger (running balance), voucher (read-only detail). Breadcrumbs, `Esc`/`Backspace` up one level, condensed/detailed toggle (`Alt+D`), period switch. Totals are summed from ledgers and a "both sides agree" check is shown. |
| Day book | `D` | Vouchers for 20 Nov 2026, each drillable to the voucher. |
| GST returns | `G`, tabs `1` `2` `3` | GSTR-1 section summary and HSN summary. GSTR-3B 3.1(a), 4(A)(5), net cash payable. 2B and IMS reconciliation: match status (matched, value differs, date differs, not in books, possible duplicate, not in 2B yet), books vs 2B values, difference, and Accept / Reject / Pending per row. Changing an action recomputes GSTR-3B. |
| Masters | `M` | Read-only list of the sample parties and items. |
| Assistant panel | `Ctrl+J`, `F9` (bill) | Three tabs: **Bill photo** (read a sample bill, then a proposed purchase voucher with an engine check against the printed total), **Describe** (natural-language entry such as "paid rent 25k to Sharma Properties by HDFC"), **Bank matching** (statement lines with suggested matches or new vouchers). |
| Go to | `Ctrl+K` or `Alt+G` | Command palette over screens, reports, ledgers, groups, voucher numbers (`#`) and commands (`>`). |
| Keyboard map | `?` or `Ctrl+/` | Full shortcut overlay. |

Light and dark themes follow the OS by default. `Ctrl+Shift+L` or the sun button switches theme,
and the choice is kept in localStorage.

## Keyboard map (highlights)

- **Anywhere:** `Ctrl+K` / `Alt+G` go to, `?` keyboard map, `Ctrl+J` assistant, `Alt+F3` company,
  `Alt+F2` period, `Esc` back.
- **Voucher types:** `F8` sales, `F5` payment, `F6` receipt, `F9` purchase from bill. These follow
  the habit Indian accountants already have, see the open questions.
- **Single-letter navigation when focus is not in a field:** `H` home, `B` balance sheet, `D` day
  book, `G` GST, `M` masters, `S` sales.
- **Voucher entry:** `Enter` next field, `Shift+Enter` previous, `↑`/`↓` in lists, Enter on an empty
  item row ends the list, `Ctrl+Enter` save from anywhere, `Ctrl+D` delete line, `Alt+C` create a
  master inline (stub).
- **Reports:** `↑`/`↓` rows, `Enter` drill in, `Esc`/`Backspace` up, `Alt+D` detailed.
- **GST reconciliation:** `J`/`K` rows, `A` accept, `R` reject, `P` pending.
- **Assistant proposals:** `Ctrl+Enter` post, `Ctrl+E` open in the voucher screen, `Esc` discard.

A context strip at the bottom always shows the keys for the current screen.

## Design decisions

- **Subject-driven palette.** The look borrows from the Indian account book (bahi and ruled
  ledger paper): cool paper background, blue ruling lines, a red double margin rule on the voucher
  sheet, and indigo ("neel") ink as the single accent. Turmeric marks pending items, leaf green
  marks matched or engine-checked items, and the margin red marks differences and errors. This keeps
  it clearly apart from the incumbent's trade dress.
- **One signature element.** The voucher sheet (ruled lines, red margin, line numbers in the
  margin, a pale "active field band" with an indigo underline) carries the identity. Everything
  else stays quiet: flat surfaces, hairline borders, small radii.
- **Dense, numeric typography.** Public Sans at 13px base, `tabular-nums` everywhere, amounts
  right-aligned with Indian grouping via `Intl.NumberFormat('en-IN')`, totals with a double rule
  (the accountant's convention). No monospace or all-caps labels.
- **Keyboard first, mouse friendly.** Every action has a key and a visible key hint. Type-ahead
  lists never accept free text that is not a master; the escape hatch is explicit (`Alt+C`).
- **Never a wrong number, made visible.** Balance sheet totals are summed, not typed, and show an
  "agree to the paisa" check or a difference. Ledger views check that the running balance equals
  the group figure. Where the sample has only a closing balance, the screen says so instead of
  inventing vouchers.
- **AI proposes, engine computes, you confirm.** A pinned contract at the top of the assistant
  panel explains this. Every proposal has two boxes: "How the assistant read it" (badge:
  assistant, turmeric) and "Proposed voucher" (badge: engine, green), where all amounts come from
  the same tax function the voucher screen uses. The engine checks its total against the printed
  bill total. Nothing posts without an explicit `Post` / `Ctrl+Enter`. The assistant refuses to
  invent ledgers ("Ramesh" example) and explains choices such as debiting Rent instead of the
  landlord.
- **Local-first cues.** "Saved locally" in the top bar. The bill photo note says the image stays
  on the machine unless cloud reading is turned on.

## Mock limitations

- One sample company. Switching company shows a toast.
- The period switcher changes labels only. The note under the report says so.
- GSTR-1 figures are static sample data. The GSTR-3B ITC baseline ("other matched invoices") is a
  constant chosen so that the opening state equals the books' GST payable (₹1,00,994.00).
- Saving a voucher shows a toast and resets the form. It does not update balances.
- IMS "no action" (deemed accepted on filing) is not modelled separately from "Pending". The mock
  only uses explicit actions.

## Revisit when the research lands

- **02-ux-keyboard.md:** confirm the voucher-type keys (`F4`–`F10` habits vs a new scheme). Check
  `Alt`/`Ctrl` chords against muscle memory (for example `Alt+C` create master, `Ctrl+A` accept, and
  Enter-to-advance vs Tab). Decide whether to ship a "classic keymap" profile. Check that F5 and F6
  conflicts with the webview/OS are handled in the Rust shell. Decide whether amounts take
  expressions such as `25k` or `=1450*40`.
- **GST and compliance research:** the exact IMS action set and deemed-acceptance rules, GSTR-3B
  table numbering and the ITC set-off order, e-invoice and e-way bill fields on the voucher, HSN
  digit requirements by turnover, B2C large thresholds.
- **Data model research:** voucher numbering series, the group tree (vertical Schedule III vs
  horizontal T-format as default), bill-wise details on receipts, godown and batch fields on items.
- **AI research:** whether bill reading is on-device or cloud by default, the confidence display,
  and how the TDS/TCS rule checks are presented.
- **Accessibility:** run a contrast audit on the turmeric and leaf badges in both themes. Add screen
  reader announcements for recomputed totals. Check focus order inside the assistant panel.
- **Layout:** the side nav may be unnecessary for keyboard users. Consider collapsing it to a rail by
  default. Test at 1366x768, the most common accountant laptop resolution.

## Round s80: ledger GST columns in the spreadsheet import

State `ca.sheet-ledger-gst` (in `mock-v2/index.html` and `states.json`): the Ledgers mapping lists
Taxability, Rate, HSN/SAC, Nature of transaction and Reverse charge after Bill by bill, all
optional; a taxable row with no rate is listed as an exception, and a filled GST column with no
Taxability column is refused with "Taxability needs a column." The export state's left-out list now
names what the import cannot read back (an item in batches, a ledger that is not taxable at a rate).

## Round s81: stock item GST columns and GST values in the import preview

State `ca.sheet-item-gst` (in `mock-v2/index.html` and `states.json`): the Stock items mapping lists
HSN/SAC, Taxability, Rate, Applicable from and Reverse charge after Godown, all optional. A Rate,
Applicable from or Reverse charge column with no Taxability column is refused with "Taxability
needs a column."; an HSN/SAC column alone is allowed. When a template maps GST columns the preview
adds the values a ready row would set (Taxability, GST rate, HSN/SAC, Applicable from, Reverse
charge; for ledgers Nature of transaction in place of the date), planned by the API and only shown
by the screen; an exception row shows none. State `ca.sheet-ledger-gst` now shows those columns
too. A template with no GST column previews as before.

## Round s88: e-way bill of a delivery note

Mock v2 states `balance-sheet.voucher-note-ewb` and `balance-sheet.voucher-note-ewb-partb` (the
delivery note DN/0001 of `ksk`): the voucher shows an e-way bill card with no IRN. Alt+B opens Part
B with "Goods move for" (Others, For own use, Job work, SKD/CKD/Lots, Line sales, Recipient not
known, Exhibition or fairs), "What the movement is" (up to 20 characters, for Others) and the usual
transport fields; Ctrl+E saves the JSON; Alt+W records the portal's answer. The screen computes
nothing. Screenshots were not captured this round (no run).

## Round s89: reverse-charge documents, part payments and withdrawing one

Mock states (`design/mock-v2/index.html`, `states.json`): `balance-sheet.voucher-rcm-part` (a
purchase paid in two parts: each payment's voucher with what it paid toward the purchase, 4,000.00
and 6,000.00 of 10,000.00, the issued one with Show and Withdraw, and a withdrawn one still listed
under its number), `balance-sheet.voucher-rcm-payment` (the payment voucher's form: only the serial
number, the date is the payment's) and `balance-sheet.voucher-rcm-withdraw` (the withdraw question:
why, and on which day). Derived figures: 4,000.00 x 2.5% = 100.00 and 6,000.00 is 250.00 - 100.00 =
150.00 of each head, so the two vouchers add up to the purchase's 250.00. The screen computes
nothing; the figures and refusals are the engine's. Hindi labels are in `hi.toml` (`rcm.*`).
Screenshots were not captured this round (no run).

## Round s90: GSTR-1 documents issued

Mock state `gst.gstr1-documents`: a line under the section table names the delivery notes and debit
notes of the period that Table 13 leaves out and says what to add on the portal. It is shown
whichever row is selected. The words and the count are the API's. Screenshots were not captured
this round (no run).

## Round s91: GSTR-3B 4(D)(2)

Mock state `gst.gstr3b-d2`: table 4 with a row "4(D)(2) Not available: time limit or place of
supply" after 4(C), holding the tax of one purchase (KP/2290, 1,00,000.00 at 9% + 9%: CGST 9,000.00
and SGST 9,000.00) that is in neither 4(A) nor 4(B)(1). The row is shown only when the books have
such credit. The screen computes nothing; the figures are the engine's. Hindi labels are in
`hi.js` and `hi.toml` (`gst.3b.ineligible_other`). The purchase entry has no field for the reason
in the mock yet. Screenshots were not captured this round (no run).

## Round s92: input credit choice on a purchase line

Mock states `purchase.input-credit-choice` (a line marked ineligible, blocked credit by default) and
`purchase.input-credit-time-limit` (the reason picked), in `mock-v2`. Alt+I on a particular of an
accounting purchase steps the choice: masters, eligible, ineligible, time limit, place of supply;
a line under the table says what was chosen and the engine's credit line follows
(Maintenance Charges 10,000.00 at 18%: tax 1,800.00, shown as 0.00 (1,800.00 not claimable)). The
stock item and ledger forms show "Is ineligible for input credit?" (Not set, Yes, No). On an item invoice (mock state
`purchase.input-credit-items`) Alt+I on an item row steps one choice for the purchase ledger the
items post to, and the line under the table names the ledger. Not offered on sales or notes. Hindi words come from `hi.toml` through `gen-hi.py`. Screenshots were
not captured this round (no run).

## Round s93: credit reversed and reclaimed by a journal

Mock states `gst.gstr3b-journal-reversal` (January 2026: a 4(B)(2) row of 1,000.00 CGST and 1,000.00
SGST from a journal, 4(C) 3,500.00 each of 4,500.00) and `gst.gstr3b-journal-reclaim` (February 2026:
a 4(A)(5) row and a 4(D)(1) row of 400.00 each, 4(C) 5,800.00 each of 5,400.00). The rows appear only
when the books have such a journal; the screen computes nothing. A reclaim above what was reversed
and not yet reclaimed is refused when the journal is saved, and the refusal gives the amount left.
The Alt+J card on the Journal screen is drawn in the follow-up below. The 4(D) note that said
4(D)(1) was not worked out now says only that interest under s.50 is not worked out. Screenshots
were not captured this round (no run).

### Round s93 follow-up: the Journal card for input credit

Mock states `journal.itc-reversal`, `journal.itc-reclaim` and `journal.itc-reclaim-refused`. Alt+J
opens the Stat Adjustment card; it now has two natures, Reverse-charge tax and Input credit. Input
credit has Reverse input credit and Reclaim input credit, the reason (goods or services not
received yet, supplier has not paid the tax, other), the other ledger, an amount per tax head and,
where a head has several tax ledgers, the ledger. The card shows "Left to reclaim on this date" per
head from the engine; Fill the lines puts the tax ledgers (credit for a reversal, debit for a
reclaim) and the other ledger in the journal. A reclaim that is too large shows the engine's
refusal with the amount left, and no Fill. On an input credit journal opened for alteration,
Alt+J shows only the amount left, with that journal left out of it. Hindi words are in `hi.js` and
`hi.toml`. Screenshots were not captured (no run).

### Round s94: what a delivery note's goods move for

Mock state `stock-note.purpose`. The head of a delivery note has a "Goods move for" choice beside
the party: Not said, Job work, Supply on approval, Liquid gas, Other cases (not a supply). The four
are rows 9 to 12 of GSTR-1 Table 13, so a note with a choice is counted in its row (first and last
number, total, cancelled, net) and one at Not said is named there as left out. The accounting
product's delivery note page has no such field; the place and the choices follow the form. Only job
work gives the e-way bill's sub supply type (Job work); for the others the user still chooses. An
alteration keeps the choice. The command line is `stock note --kind delivery-note --purpose ...`
and `edoc ewb --delivery-note` takes the sub supply type from a job work note when none is given.
Hindi words are in `hi.js` and `hi.toml`. Screenshots were not captured (no run).

## Round s95: Rule 42, the reversal of shared input credit

Mock states `gst.rule42-month`, `gst.rule42-marks`, `gst.rule42-none`, `gst.rule42-year`,
`gst.rule42-year-less` and `journal.itc-rule42`. Alt+R on GSTR-3B opens the month's report: E and F,
then T, T1, T2, T3, T4, C1, C2, D1, D2, C3 and the amount to reverse per tax head, what journals
already reverse and what is still to reverse; the amount to reverse is T1 + T2 + D1 + D2, as
only C1 is credited and T3 is already in 4(B)(1). E opens the form where the user types the credit used
for one purpose only (T1, T2, T4, capital goods) and whether the common credit is partly
non-business; Ctrl+A keeps it, as a setting of the company. Credit not typed is treated as common
credit and the report says so. Y shows the financial year worked out again: the final reversal, what
the months reversed, the extra to reverse (with interest due from 1 April, no amount) or the excess
to claim again, the last day (30 September after the year), and each return period. In the year the journals go
first against T1 + T2, with its own row for what is short; a year not over (`gst.rule42-year-open`)
shows its figures as so far, no advice, and names tax periods left out before the registration.
Ctrl+E saves the working as text. The Journal card
(Alt+J) offers the reason "Exempt and non-business supplies (Rule 42(1))" for a reversal, and the
Rule 42 reversal goes in GSTR-3B 4(B)(1). Screenshots were not captured (no run).

