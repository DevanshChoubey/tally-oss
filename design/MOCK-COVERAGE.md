# Mock coverage: app screens and states against the mock

Rounds S12 and S12b (2026-11-25). The mock (`design/mock-v2/index.html`) is the source of truth. This file
lists every screen and state the app reaches, and the mock state that shows it, or MISSING.
Sources read: `crates/ledgerly-app/src/screens/*`, `shell/navigate.rs` (screen keys and report
kinds), `shell/welcome.rs`, `screens/import/*`, `screens/audit.rs`, `screens/print_job.rs`,
`screens/gst/draw.rs`, `screens/voucher_entry/*`, `screens/item_invoice/*`,
`examples/ui_snapshots.rs` (the `cold.*` and state captures), `design/app-captures/*`.

Status: **covered** = a mock state exists (new in S12 where marked); **MISSING** = the app has the
state and the mock does not; the reason is in the last column.

## Covered before S12

| App screen or state | Mock state | Status |
|---|---|---|
| Home (default, empty, loading, loading with the name not known, the same with the AI tier not read (later release), AI off, nudge open) | home.default, home.empty, home.loading, home.loading-unnamed, ai.home.loading-unnamed, home.ai-off, home.nudge-open | covered |
| Command palette (default, search, voucher, ask, entry, commands, no results) | palette.* (7) | covered |
| Ask your books (result, loading, ambiguous, unsupported, AI off) | ask.* (5) | covered |
| Item invoice, sales (default, B2C, inter-state, item list, validation, locked, save confirm, saved) | sales-invoice.* (8) | covered |
| Bill photo purchase (reading, proposal, blank field, total mismatch, duplicate, cloud consent, unreadable, accepted, AI off) | purchase-bill.* (9) | covered |
| Plain-words entry (proposal, Hinglish, unknown name, drafting, rejected, AI off) | quick-entry.* (6) | covered |
| Payment (default, bill-wise, overdraft) and receipt | payment.* (3), receipt.default | covered |
| Balance sheet (condensed, detailed, group, ledger, voucher, computing, provisional) | balance-sheet.* (7) | covered. The ledger vouchers report is balance-sheet.ledger |
| Day book (day, November, empty) | day-book.* (3) | covered. The app has no separate filters; Alt+F2 period is day-book.month |
| Insert, add and duplicate a voucher from a list (Alt+I, Alt+A, Alt+2) | day-book.insert-question, day-book.insert-plain, day-book.insert-refused, day-book.insert-done, day-book.add-question, day-book.add-held | mock drawn (round s102); screen built; app and mock captures not taken (no run allowed this round) |
| GST returns: GSTR-1, correction, GSTR-3B, 2B/IMS recon, recon empty, import error, period locked, recon explain | gst.* (8) | covered for those states |
| Bank reconciliation (matching, AI suggestions, new ledger, empty, import error, AI off, statement) | bank.* (7) | covered |
| Alt+D on a voucher of a type that renumbers: how many numbers change; a held number gives the choice to delete and keep the later numbers | day-book.delete-question, day-book.delete-held | mock drawn (round s104); screen built (s104_delete_keys); app and mock captures not taken (no run allowed this round) |
| Bank reconciliation, several vouchers from marked lines (Space, Alt+C), a refused line | bank.marked-lines, bank.multi-voucher, bank.multi-refused | mock drawn (round s104); screen built (s104_bank_multi_screen); app and mock captures not taken (no run allowed this round) |
| Bank reconciliation, Alt+C on a line that may be in the books already: the voucher is named and a second one needs an answer | bank.in-books | covered; mock and app captures taken (round s111) |
| GSTINs of the company: one, another refused, added, old vouchers counted and recorded | gst-registrations.one, .refused, .added, .counted, .recorded | covered; mock and app captures taken (round s111) |
| The row that asks which GSTIN a voucher belongs to | sales-invoice.gstin-choose, sales-invoice.gstin-chosen, payment.gstin-choose | covered; mock drawn, mock and app captures taken (round s111) |
| Statements and letters (Alt+L from a party's vouchers or the outstanding bills): statement, reminder, wording, saved | party-docs.statement, .reminder, .wording, .done | covered; mock drawn, mock and app captures taken (round s111) |
| Masters (ledgers, party detail, items, create ledger, GSTIN error, suggested ledger) | masters.* (7) | covered |
| Review queue (default, empty) | review.* (2) | covered |
| Keyboard map (classic, standard) | keys.* (2) | covered |
| Company setup (welcome, company, GSTIN error, features, keyboard, backup, done; the keyboard and AI steps were removed in round s29, UX review F-05, and the keyboard step came back in round s42). Also the first-run start with no recent companies | setup.welcome, .company, .gstin-error, .features, .keyboard, .backup, .done | covered. setup.welcome is the no-recent start; setup.keyboard (round s42) picks classic or standard keys, stored with the new company (`screens/setup.rs` `Step::Keyboard`) |
| AI and privacy (local, cloud, off) | ai-settings.* (3) | covered |
| Balance sheet loading, provisional | balance-sheet.loading, balance-sheet.provisional | covered |

## Added in S12 (25 states)

| App screen or state | Mock state (new) | Notes |
|---|---|---|
| Purchase, typed by hand (F9 without the bill reader), default | purchase.default | Supplier Nilgiri Steel (29), place of supply 27 Maharashtra, IGST, PB/0145, total 51,141.00 (hand check in the code) |
| Purchase, validation errors | purchase.validation-error | Missing quantity and unknown item, from the app's wording |
| Credit note, default | credit-note.default | CN/0001 against SI/0412, CGST and SGST, total 5,959.00 |
| Credit note, validation error | credit-note.validation-error | Line with an item and no quantity (the app's refusal); tax Not computed |
| Debit note, default | debit-note.default | DN/0001, 2 HDPE coils back to Rupa Polymers against RP/5398 (PB/0125), IGST 738.00, total 4,838.00 |
| Debit note, validation error | debit-note.validation-error | Line with an item and no quantity (the app's refusal) |
| Debit note raised on a customer (Alt+U), 1,000.00 price rise on SI/0412, CGST and SGST 90.00 each, total 1,180.00 | debit-note.customer, hi.debit-note.customer | covered (round s105) |
| Debit note on a customer, print preview titled Debit Note | debit-note.customer-print | covered (round s105) |
| GSTR-1 Table 9B, 12 and 13 rows of that note | gst.gstr1-customer-debit | covered (round s105) |
| Journal, default | journal.default | JV/0033, 1,840.00 both sides |
| Journal, does not balance | journal.validation-error | Difference 360.00 shown, Save blocked |
| Contra, default | contra.default | CT/0022, 30,000.00 cash to bank |
| Contra, validation errors | contra.validation-error | No account picked, zero amount (app wording) |
| Bank account chooser | bank-chooser.default | Two accounts, balances from the engine |
| Start screen with recent companies (cold.start-open-selected) | start.recent | |
| Profit and loss, default and detailed | profit-and-loss.default, profit-and-loss.detailed | Trading account then profit and loss, groups (ledgers in detailed, Alt+F1); nett profit 16,96,569.70 equals the balance sheet's profit to date |
| Profit and loss, Auto Column | profit-and-loss.auto-column, profit-and-loss.monthly, profit-and-loss.monthly-unsupported | Alt+N lists None, Monthly and Quarterly; each column is the report for its period alone, one figure per line; the sample company's refusal names the month. The app's capture of `.monthly` waits for a company whose profit and loss the engine computes (the sample's is refused, see PARITY-GAPS); the engine and screen are tested in `s39_monthly_columns.rs` and `s39_auto_column.rs`. |
| Profit and loss and balance sheet, Stock Valuation Methods (round s101) | profit-and-loss.methods, profit-and-loss.methods-refused, balance-sheet.methods | Alt+N adds Stock Valuation Methods to the list on these two reports: the report as it stands, then FIFO, Average Cost and Last Purchase Cost, every item valued by the column's method (opening stock too); a method that cannot value an item refuses the report naming the item and the method. Mock states are drawn; no capture was made this round (nothing is built or run locally). |
| Stock summary, Alt+N Auto Column and Stock Valuation Methods (round s106) | stock-summary.auto-column, stock-summary.methods, stock-summary.methods-refused, hi.stock-summary.methods | The list holds None and Stock Valuation Methods; then the report as it stands and the closing value under FIFO, Average Cost and Last Purchase Cost for each item and the total; an item a method cannot value reads Not shown in that column and so does the column's total, naming the item. Captured in light, dark and high contrast. |
| Trial balance, Auto Column (round s41) | trial-balance.auto-column, trial-balance.monthly | Alt+N lists None, Daily (round s43), Monthly and Quarterly; each column is the closing balances at its end in a Debit and Credit pair, a row nil in a month blank; two-line heading, sideways scroll (`report_view/auto_column.rs`) |
| Balance sheet, Auto Column (round s41) | balance-sheet.auto-column, balance-sheet.monthly | One figure per row under each month, liabilities then assets; the profit and loss on the side its sign gives |
| A group's drill, Auto Column (round s42) | balance-sheet.group-auto-column, balance-sheet.group-monthly | Alt+N on the group ledgers drill; Monthly or Quarterly shows the group summary's Debit and Credit pair per column, None brings the drill back; a ledger opened from it opens in one column |
| A report with Daily columns (round s43): a column per day, scrolled sideways | trial-balance.daily | Round s44: a Debit and Credit pair per day headed 01-Aug-2026 and on, the card scrolled sideways |
| Profit and loss, provisional stock | profit-and-loss.provisional | Pickaxe below zero on 19 Nov, back to 70; closing stock marked Provisional |
| Print preview (Ctrl+P) | profit-and-loss.print-preview | The engine's own pages and a card with Save as PDF; paper printing is not built; the same preview serves every report and the invoice, which has no mock state |
| PDF saved | profit-and-loss.print-saved | |
| PDF not saved (file open elsewhere) | profit-and-loss.print-failed | |
| Trial balance | trial-balance.default | The sample's ledgers (CGST, SGST, IGST as one ledger each), engine group names, total 1,25,33,742.30 |
| Outstanding receivables | outstanding.receivables | Due from credit days; overdue from the engine |
| Outstanding payables | outstanding.payables | |
| Stock summary | stock-summary.default | Total equals closing stock on the balance sheet |
| Stock summary, provisional item | stock-summary.provisional | Quantity 70, value 32,900.00 kept and marked Provisional |
| Audit, edit log | audit.default | The engine's shape: Seq, Date, Time, User, Action, Object, Reason, Field, Before, After; 14 posted vouchers, 1 to 20 Nov |
| Audit, integrity certificate | audit.integrity | |
| Audit, edits after lock | audit.unsupported | State id kept; the engine returns a table, empty here (the lock was recorded after every voucher) |

## Added in S12b (30 states)

Round 2 of S12 (same day). Each row names the app code it follows. Sample figures and sample
engine reasons are marked as such; the wording follows the app.

| App screen or state | Mock state (new in S12b) | Source in the app |
|---|---|---|
| Home, GST cash payable tile not readable | home.gst-unsupported, home.new-tab | `screens/home/kpi.rs` gst_tile: "Needs GSTR-2B", "not readable yet" |
| Home, new tab with a company open (Ctrl+T) | home.new-tab | `shell/mod.rs` NewTab: a Gateway (Home) tab; the strip shows "Home" and "Home 2" |
| Profit and loss, computing | profit-and-loss.loading | `report_view/mod.rs` draw_loading: "Computing from all vouchers…", Esc cancels |
| Profit and loss, preparing the PDF (Ctrl+P) | profit-and-loss.print-busy | `print_job.rs` is_busy: the app shows no text, so the line is a proposal (PARITY-GAPS) |
| Profit and loss, not printed | profit-and-loss.print-error | `print_job.rs` print_notice: "{title} was not printed: {reason}" |
| Trial balance, computing | trial-balance.loading | draw_loading (shared by every report) |
| Outstanding receivables, computing | outstanding.loading | draw_loading |
| Stock summary, computing | stock-summary.loading | draw_loading |
| Audit, reading the log | audit.loading | `audit.rs` body_ui: "Reading the audit log..." |
| Audit, log could not be read | audit.failed | `audit.rs` AuditState::Failed, set_failed, shown in the error colour |
| GSTR-1 not loaded for the period | gst.gstr1-not-loaded | `gst/draw.rs` draw_not_ready Feed::NotLoaded: "Not loaded for this period yet." |
| GSTR-3B not loaded for the period | gst.gstr3b-not-loaded | same |
| GSTR-1 refused by the engine | gst.gstr1-unsupported | Feed::Unsupported: "Not supported yet: what (reason)" (`wire.rs` unsupported_message) |
| GSTR-3B refused by the engine | gst.gstr3b-unsupported | same |
| GSTR-1 sections could not be built | gst.gstr1-failed | `gst/worker.rs` failed(): "{what} could not be built", with the error as the reason |
| Masters, no ledgers yet | masters.empty | `masters.rs` draw_no_rows: "No ledgers yet", "Create the first ledger with Alt+C." |
| Masters, no stock items yet | masters.items-empty | same, for stock items |
| Masters, new stock item form | masters.create-item | `masters/form_ui.rs` stock item fields: Name, Alias, Under, Unit, Valuation, HSN/SAC, Track batches |
| Masters, balances loading | masters.loading | `masters/balances.rs`: dashes until the engine answers; the heading hint is hover text only |
| Masters, filter matches nothing | masters.no-match | `masters.rs` draw_no_rows: "No ledgers matches 'zzqx'." (the app's wording) |
| Import, one-step, idle | import.default | `import/view.rs` draw_direct; the step-by-step panel shows as not connected |
| Import, no company open | import.no-company | `import/view.rs` Step::Detect with no company: note and "Back to setup" |
| Import, company name missing | import.validation-error | `import/direct.rs`: "Error: enter the name of the company in the other app" |
| Import, port not in range | import.port-error | `import/direct.rs`: "\"99999\" is not a port number (1 to 65535)" |
| Import, running | import.running | `import/direct.rs` DirectState::Running: "Importing..." |
| Import, finished | import.imported | `ledgerly-api/src/tally_import.rs` ImportSummary Display (sample counts from the sample company) |
| Import, refused as not supported | import.refused | DirectState::Refused, unsupported_text (sample voucher type) |
| Import, failed | import.failed | DirectState::Failed: "could not import ... : {error}" (sample error) |
| Cold start, new tab (Ctrl+T, no company) | setup.new-tab | `shell/mod.rs` NewTab opens SetupScreen; `shell/chrome.rs` tab strip; titles "Company setup", "Company setup 2" |
| Cold start, sidebar collapsed (Ctrl+\) | setup.rail | `shell/sidebar.rs` 60 px rail; labels hidden |

Notes on the S12b rows:

- The rail resets on navigation in the mock (`railOn` is set from every hash). The app keeps the
  rail until it is toggled again. Recorded in PARITY-GAPS.
- Import and the report states above use the sample company. The import counts are the sample's
  own (14 vouchers, 43 ledgers), not a real import.

## Still MISSING (after S12b)

Each row below is in the app code but the app cannot reach it from the UI, or it is reached only
with a sample that the mock does not hold. The reason is exact.

| App screen or state | Why it has no mock state |
|---|---|
| Import, choose company, pull (running, cancelling, cancelled, failed), map (not started, working, unmapped, ready), reconcile (committing, commit failed, reconciling, failed, ready) | Not reachable in this build. `screens/import/view.rs:198` sets `STEP_BY_STEP_CONNECTED = false`, so the step-by-step controls are disabled and the screen says so (`import.default`). The steps are built and tested in `tests/u10_import_wizard.rs` but no UI path opens them. Designing them now would design screens users cannot open. |
| Open a company file, "Working on the company file..." (`shell/welcome.rs`) | `WelcomeScreen` is created only by `Shell::with_welcome`, which the app never calls; it is used by tests (`tests/u1_shell.rs`, `tests/s7_zoom.rs`). The cold start is `SetupScreen` (`Shell::cold_start`), which the mock covers. |
| Masters: "Not supported yet" notice (`masters.rs` line 2068) | Shown only after a masters action returns Unsupported. The sample engine does not refuse a masters action, so no reachable mock state shows it. The same wording is shown on the GST screen (gst.gstr1-unsupported). |

Former MISSING rows, now covered: cold new tab and cold rail (setup.new-tab, setup.rail), import's
entry card (setup.welcome links to import), profit and loss, trial balance, outstanding and stock
summary loading, print busy and its error, audit loading and failed, GSTR-1 and GSTR-3B not
loaded and unsupported, masters empty and loading variants.

## Open items for the designs above

- Rule 53(1A) of the CGST Rules: the credit note footer cites it from the taxguru commentary
  (read 2026-11-25), not the CBIC text. The debit note footer no longer says anything about
  rule 53 or input tax reversal: the page read says nothing about a buyer's reversal.
- Debit notes: s.34(3) puts a GST debit note with the supplier. The purchase-return booking in
  debit-note.default (a note to the supplier at the bill's rate, IGST by the engine) needs a GST
  adviser's check before the app's GST treatment is final.
- Voucher numbers shown in the mock are the sample's next numbers: PB/0145, CN/0001, DN/0001,
  JV/0033, CT/0022 (the engine counts from the highest number of each type).
- Profit and loss layout: the page https://help.tallysolutions.com/profit-and-loss-statement-tally/
  (read 2026-11-25) documents the horizontal form, "Show with Gross Profit" and a detailed view;
  the group order inside each side follows the owner's brief of 2026-11-25.
- import.imported uses neutral wording ("the other program's company"), no product name.
- Tally voucher fields (credit note reference, journal and contra rules) were found only as search
  snippets, not full pages. The layouts here follow the app's own forms and the GST rule, not a
  field-by-field copy of any other product.
- Tally Journal (`journal.*`) and Contra (`contra.*`): the Journal page was read (te9rel62
  release). The Contra page URL returned a "lost your way" page, so contra rules are not checked
  against Tally.
- Tally print preview and the edit log: no page URL was reachable from the pages read, so the
  print and audit states are not checked against Tally's help. They follow the app's own behaviour.
- Print busy (`profit-and-loss.print-busy`): the line "Preparing the PDF. The preview opens when it
  is ready." is the app's own wording (S14; the mock said the save dialog opens, which Ctrl+P no
  longer does). The app shows the same line.
- Audit: the integrity certificate's zero broken links is the mock's sample state, not a computed
  result.

## Round s30 recapture (2026-12-05)

Every registered app state was captured again in light, dark and high contrast (448 each, 1344 in
all), all from commit 9863edad, with `design/app-captures/capture.sh` under Xephyr (the cold-start
audit set with `--audit` earlier in the round). `design/COMPARE.md` pairs every one of them with the mock. New since S12b, each with a mock
state captured in three themes: `lan.off`, `lan.on-empty`, `lan.on`, `lan.stop-ask`, `lan.join`,
`lan.join-connecting`, `lan.join-wrong-code`, `lan.join-unreachable`, `lan.join-sign-in`,
`lan.join-sign-in-wrong`, `lan.joined`, `home.host-lost`, `home.host-sign-in`, `journal.number-taken`,
`payment.create-ledger`, `sales-invoice.create-item`.

Mock states with no app capture (32 per theme):

| Mock states | Why there is no app capture |
|---|---|
| `ask.*`, `ai.ask.loading`, `purchase-bill.*`, `quick-entry.*`, `bank.suggested-ledger`, `masters.suggested-ledger` (25) | The assistant's screens. Release 1.0.0 ships without AI (decision of 2026-11-26), so the app never reaches them; the `ai.*` states that show the AI-off cards are captured. |
| `start.opening`, `company.loading` | Captured since round s31: the capture tool holds file jobs (`ledgerly_app::shell::hold_file_jobs`) so the Start list stays opening, and takes the books away behind the held worker for the company details. |
| `tds.statement-27q`, `gst.gstr1-failed`, `gst.gstr1-unsupported`, `audit.failed`, `profit-and-loss.print-error` | Failure and one-form states with no fixture in the capture tool yet. NOT CAPTURED. |

Differences found by looking at the pairs and fixed this round: the restore-refused capture opened
two Backups screens (two crumbs), backups list their kind as a badge as the mock does, a bank line
waiting for a match says "Unmatched", the mouse wheel scrolls a type-ahead list again (it was held
at the highlighted entry); a restore's notice has its first sentence in bold, the toast opens with
a check. The `lan.*`, `home.host-lost`, `home.host-sign-in` and `journal.number-taken` pairs were
looked at in dark and high contrast as well: the same layout; `home.host-*` score low because Home's
chart and nudges hold other fixture data. Of the lowest SSIM pairs, the two looked at
(`small.sales-invoice.default`, `import.file-transactions`) differ in where the mock's page is
scrolled, not in layout; the rest of the worst 20 (import, audit, pay heads, budgets) were not looked
at one by one. Differences seen and left, each recorded in PARITY-GAPS: the bank screen has no "AI
suggestions" or "Needs a new ledger" tab (no assistant in this release; the tab is NOT BUILT);
neutral badges carry a ring glyph (DESIGN.md); the payroll fixture company has GST, bank
reconciliation, inventory and bill-wise off, so its sidebar leaves those rows out (F-26).

## Round s32 (2026-12-06)

New states, each in the mock before the app and captured in three themes: `home.nudge-open` with the
compare dialog's "Not a duplicate" (Alt+D), and `sales-invoice.export-port-error` (a port code of
seven characters, refused at Enter; GSTR-1 data capture page, read 2026-12-06), and
`ca.sheet-all-companies` (Save for, Alt+S: a mapping template saved for all companies); the
`ca.sheet-*` states now draw Save for and the saved templates of each scope. `audit.loading` is
captured again (the capture opens the Edit log first).

## Round s33 (2026-12-06): voucher alteration of the other kinds

Each state was in the mock before the app and captured in three themes. The app screens are covered by
the round's tests; their app captures and COMPARE scores are not taken yet (see the round's report).

| App screen or state | Mock state | Status |
|---|---|---|
| Item invoice alteration (Enter on an invoice) | sales-invoice.alter, day-book.altered-invoice | covered (round s52: day-book.altered-invoice app capture, three themes) |
| Sales invoice, cost centres of an item line when the sales ledger takes them (round s47) | sales-invoice.cost-centres | covered (app capture) |
| Cash sale alteration: received in Cash, buyer as party | sales-invoice.alter-cash | covered (round s52: app capture, three themes) |
| Stock journal, delivery/receipt/rejection note, order and physical stock alteration | stock-journal.alter, stock-note.alter, order.alter, physical-stock.alter | covered (round s51: app captures, three themes) |
| Payroll voucher alteration (date, payroll ledger, narration; the engine's journal) | payroll.voucher-alter | covered (round s52: app capture, three themes) |
| Voucher with TDS alteration: opened as typed, the TDS card worked out again | journal.alter-tds | covered (round s52: app capture, three themes) |
| Voucher in a foreign currency alteration: amounts as typed ($500 @ 82) | contra.alter-forex | covered (round s52: app capture, three themes) |
| Export invoice in a foreign currency alteration: rate and bills as typed | sales-invoice.alter-forex | covered (round s53: app capture, three themes) |
| Stock journal alteration: godown allocation, allocation's own rate, manufacturing journal, its additional cost | stock-journal.alter-godowns, stock-journal.alter-alloc-rate, stock-journal.alter-mfg, stock-journal.alter-mfg-additional | covered (round s53: app captures, three themes) |
| Voucher on two cost categories alteration: parts with their categories | payment.alter-cost-categories | covered (round s53: app capture, three themes) |
| A voucher that opens for display only, with the reason | balance-sheet.voucher (the Audit card says why) | covered |
| Payment with two credit lines altered in double entry mode (PY/0305, round s34) | payment.alter-double-entry | covered (round s51: app capture, three themes, lock moved back to 1 Apr) |

## Round s109 (2026-12-21): group companies, period, F3 and Hindi refusals

Mock first, then the app (written, not built or run); captured in light, dark and high contrast, each
with a Hindi twin (`hi.` prefix). The group states of round s108 were captured again: their key bar
now names Alt+F2 Period and F3 Switch company, and their refusals are the app's own en/hi text.

| App screen or state | Mock state | Status |
|---|---|---|
| The period field on a group's report (Alt+F2) | group.period | covered in the mock; screen written (round s109), not run |
| A period before the group starts, refused naming the group | group.period-refused | same |
| A period before a member's books, refused naming the member | group.period-refused-member | same |
| F3 on a group's report, or from a company: the companies and the group companies | start.switch-groups | same |
| The group refusals read in Hindi | hi.group.period-refused, hi.group.period-refused-member, hi.group.member-refused, hi.group.print-refused, hi.group.create-one, hi.group.create-same-name, hi.group.create-early | same |

## Round s108 (2026-12-21): group companies

Mock first, then the app (written, not built or run); captured in light, dark and high contrast, each
with a Hindi twin (`hi.` prefix).

| App screen or state | Mock state | Status |
|---|---|---|
| Company picker with a group company beside the companies | start.groups | covered in the mock; screen written (round s108), not run |
| Delete a group company: only the group file goes, members untouched | start.group-delete-ask | same |
| Create group company: empty, and the refusals (one member, two members of one name, start before a member's books) | group.create, group.create-one, group.create-same-name, group.create-early | same |
| Alter group company, and the refusal to go below two | group.alter, group.alter-two | same |
| The group's Trial Balance, Balance Sheet and Profit & Loss A/c with the note that balances between members are not removed | group.trial-balance, group.balance-sheet, group.profit-loss | same |
| Alt+N listing None and Member Companies | group.auto-column, group.auto-column-member | same |
| The Member Companies columns of the three reports | group.trial-balance-by-member, group.balance-sheet-by-member, group.profit-loss-by-member | same |
| A member that cannot be opened, named | group.member-refused | same |
| Print refused in words; export written | group.print-refused, group.exported | same |

## Round s107 (2026-12-21): the e-invoice of a debit note on a customer

Mock first, then the app; captured in light, dark and high contrast.

| App screen or state | Mock state | Status |
|---|---|---|
| Saved debit note on a customer, e-Invoice card with the IRN not recorded | balance-sheet.voucher-debit-irn | covered (round s107; s107_debit_edoc_screen) |
| The same note after Alt+N: IRN, Ack No. and Ack Date, no e-way bill | balance-sheet.voucher-debit-irn-recorded, hi.balance-sheet.voucher-debit-irn-recorded | covered (round s107; s107_debit_edoc_screen, s107_debit_note_einvoice) |
| Alt+B or Alt+W on the note, which its card does not list: no e-way bill, in words | balance-sheet.voucher-debit-ewb-refused | covered (round s107; s107_debit_edoc_screen) |
| A price rise of goods: the e-invoice exported with quantity 0 and the unit | balance-sheet.voucher-debit-goods | covered (round s107; s107_debit_note_einvoice) |
| The e-invoice report (subtitle names debit notes) with two pending DBN rows | einvoice.debit-note, hi.einvoice.debit-note | covered (round s107; s107_debit_note_einvoice) |

## Round s37 (2026-12-06): choosing the voucher type on entry

Mock first, then the app; both captured in three themes.

| App screen or state | Mock state | Status |
|---|---|---|
| A kind's key with more than one active type: Select voucher type | voucher-type-pick.sales | covered |
| F10 on a voucher screen: Other Vouchers, every active type | voucher-type-pick.other | covered |

## Sources (read 2026-11-25)

Statute and rules (CBIC text, read as PDF text with pdftotext; not commentary):

- CGST Act 2017, updated to 31.08.2021: https://cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf
  (PDF p.63): s.34(1) credit note, s.34(2) declaration in the return, s.34(3) debit note, s.34(4)
  declaration of the debit note in the return.
- CGST Rules 2017, Part A: https://cbic-gst.gov.in/pdf/24092021-CGST-Rules-2017-Part-A-Rules.pdf
  (PDF pp.60-61, printed "Page 60 of 169"): rule 53(1A)(a)-(i), the particulars of a credit or
  debit note. (g) is the serial number and date of the corresponding tax invoice or bill of supply.
  Rule 53 (original, not 1A) sets the particulars of a revised invoice and is not the note rule.
  Note: the 2026-11-25 research of this round first used a commentary (taxguru.in); the text above
  replaces it.

TallyPrime help (help.tallysolutions.com, pages fetched and body text extracted 2026-11-25):

- Recording Credit Note: https://help.tallysolutions.com/docs/te9rel65/Voucher_Entry/Accounting_Vouchers/Credit_Note_Entry.htm
  (voucher and invoice mode, F11 features, Ctrl+F8, Ctrl+V; sample: goods sold returned by a customer)
- Recording Debit Note: https://help.tallysolutions.com/docs/te9rel65/Voucher_Entry/Accounting_Vouchers/Debit_Note_Entry.htm
  (Ctrl+F9, Ctrl+V; sample: goods purchased returned to a supplier)
- Recording a Journal Entry: https://help.tallysolutions.com/docs/te9rel62/Voucher_Entry/Accounting_Vouchers/Creating_a_Journal_Entry.htm
  (F7; narration keys Alt+R, Ctrl+R; the page covers the interest example, not a balance check)
- Display Receivables (bills receivable, invoice by invoice, effective date, due-on, Shift+Enter
  breakup, F1 Detailed): https://help.tallysolutions.com/docs/te9rel65/Reports/MIS_Reports/display_receivables.htm
- Ledger Outstandings Report: https://help.tallysolutions.com/docs/te9rel65/Reports/MIS_Reports/Ledger_Outstandings_Report.htm
- Ageing Analysis Report (ageing by bill date or by due date, age periods set by the user):
  https://help.tallysolutions.com/docs/te9rel65/Reports/MIS_Reports/Ageing_Analysis_Report.htm
- Not readable: Contra Entry (URL returned a "lost your way" page); Print and Edit Log pages (no
  URL found in the pages read).

Primary sources for the app's own behaviour: `crates/ledgerly-app/src/**` (the files named in
each row above) and `crates/ledgerly-api/src/tally_import.rs`.

## Round s44 (2026-12-07): Order No(s) in a note's head, Ledger Monthly Summary

| App screen or state | Mock state | Status |
|---|---|---|
| Delivery or receipt note, Order No(s) list in the head: End of List, then the party's pending orders; a picked order fills a line per pending item | stock-note.order-nos | covered |
| Ledger Monthly Summary: F6 on a ledger's vouchers; each month's Debit, Credit and Closing Balance after the opening; Enter opens a month | balance-sheet.ledger-monthly | covered |

Coordinator ruling (2026-12-07): a table that scrolls sideways keeps the ledger's name whole. `trial-balance.monthly` and `balance-sheet.group-monthly` now give their label column `min-width:240px`, as `trial-balance.daily` does, instead of wrapping names; recaptured in three themes. `balance-sheet.monthly` and `profit-and-loss.monthly` fit the card and do not wrap, so they are unchanged.

## Round s45

| Behaviour | Mock state | App |
|---|---|---|
| Step-by-step import, step 2: companies found at the one-step form's host and port, the books' period shown (round s46) | import.wizard-detected | built (s46_import_stepwise) |
| Step-by-step import from an exported file, step 2: the file by its name with the period (round s47) | import.wizard-file-chosen | built |
| Step-by-step import from an exported file, step 3: read and mapped in one go (round s47) | import.wizard-file-reading | built; no app capture (the read of a small file ends before a frame is drawn) |
| Step-by-step import from an exported file, done: no other app to check against (round s47) | import.wizard-file-imported | built |
| Step-by-step import, step 3: the chosen company is read and mapped, nothing written; one row per part with the count read; Esc cancels (rounds s46, s47) | import.wizard-pulling | built (round s47: app capture from a fake app that holds its fourth voucher window) |
| Step-by-step import, step 3: Esc while reading; the request already sent finishes first (round s47) | import.wizard-pull-cancelling | built |
| Step-by-step import, step 3: the read cancelled; nothing written, the replies stay in the capture folder (round s47) | import.wizard-pull-cancelled | built |
| Step-by-step import, step 4: counts read, changes, what is left out; Enter imports (round s46) | import.wizard-map | built (s46_import_stepwise) |
| Step-by-step import, step 4: the mapping refuses the company; Import disabled (round s46) | import.wizard-map-refused | built (round s47: app capture from a fake app with a voucher holding a stock line) |
| Step-by-step import, step 4 done: the import's summary, Enter checks (round s46) | import.wizard-pulled | built |
| Step-by-step import, step 5: the check against the other app, Ctrl+P prints (round s46) | import.wizard-reconcile | built |

## Round s48

| Behaviour | Mock state | App |
|---|---|---|
| Bank reconciliation, Alt+C on a line a saved rule fits: the voucher from the line with the rule's ledger filled in and the rule named | bank.rule-voucher | built (s48_bank_rules_screen; app capture) |
| Bank reconciliation, Alt+R: the saved rules in order, a new rule (pattern, which lines, ledger), Ctrl+A adds, Alt+D removes | bank.rules | built (s48_bank_rules_screen; app capture) |
| e-Invoice, Space marks pending invoices and Ctrl+E opens the export card (count, numbers, folder) | einvoice.export | built (s48_einvoice_export_screen; app capture) |
| e-Invoice, Ctrl+A exports the invoices into one JSON array file (split at 1,000,000 bytes) and lists each file or why not | einvoice.exported | built (s48_einvoice_export_screen, s48_einvoice_bulk_export; app capture) |
| e-Invoice, a pending invoice and an IRN marked: the card lines up generation and cancellation, with the cancel reason (1 or 2) and remark | einvoice.export-cancel | built (s50_einvoice_cancel_export; app capture) |
| e-Invoice, Ctrl+A writes the generation file and the IRP's bulk cancel file; nothing is recorded | einvoice.exported-cancel | built (s50_einvoice_cancel_export, s50_irn_bulk_cancel; app capture) |

## Round s56 (2026-12-08): Daily Breakup of Ledger

| App screen or state | Mock state | Status |
|---|---|---|
| Daily Breakup of Ledger: Ctrl+F6 on a month of the Ledger Monthly Summary (or on the ledger's vouchers); each day's Debit, Credit and Closing Balance after the opening; Enter opens a day | balance-sheet.ledger-daily | built (s41_tb_auto_column, rp5_ledger; app capture) |
| Ledger Monthly Summary, Auto Column: Alt+N lists None (the months) and Quarterly | balance-sheet.ledger-monthly-auto-column | built (s41_tb_auto_column; app capture) |
| Ledger Monthly Summary, Quarterly: the Closing Balance at each quarter's end, side by side | balance-sheet.ledger-quarterly | built (s41_tb_auto_column, rp5_ledger; app capture) |
| Ledger Monthly Summary, F12 Show Total Column (No or Yes) | balance-sheet.ledger-quarterly-configure | built (s41_tb_auto_column; app capture) |
| Ledger Monthly Summary, Quarterly with the Total column (the total of the quarters' closing balances) | balance-sheet.ledger-quarterly-total | built (s41_tb_auto_column, rp5_ledger; app capture) |
| Daily Breakup, F12 Show Highest Balance & Lowest Balance (No or Yes) | balance-sheet.ledger-daily-configure | built (s41_tb_auto_column; app capture) |
| Daily Breakup with the highest and lowest balance, every tied day named | balance-sheet.ledger-daily-highlow | built (s41_tb_auto_column, rp5_ledger; app capture) |

## Round s67 (2026-12-09): exports of services

| App screen or state | Mock state | Status |
|---|---|---|
| Sales invoice to a buyer outside India: Service place of supply after the port code, Outside India (an export of services, IGST Act s.2(6), s.13) or In India; blank for goods | sales-invoice.export-service (and the field in sales-invoice.export, sales-invoice.export-port-error) | built (s23_export_invoice_screen, g6_classify, g4_compute, g8_gstr1, s23_einvoice_exports; app capture) |

## Round s67 (2026-12-09): the step-by-step import's last year

| App screen or state | Mock state | Status |
|---|---|---|
| Choose step with books from before the current year: Left and Right choose the last year; the period ends on its 31 March | import.wizard-last-year | built (s67_import_last_year, w3_tally_import, w3_import; app capture) |

## Round s67 (2026-12-09): deemed exports

| App screen or state | Mock state | Status |
|---|---|---|
| Sales ledger altered: GST details with the nature of transaction Deemed Exports Taxable (Intrastate Deemed Exports Taxable also offered) | masters.deemed-export-sales-ledger | built (g6_classify, s48_import_ledger_gst; app capture) |

## Round s110 (2026-12-21): several GSTINs

| App screen or state | Mock state | Status |
|---|---|---|
| GSTINs of the company, from Company details (F11) or the palette: the GSTINs held, another one added, a wrong one refused | gst-registrations.one, gst-registrations.added, gst-registrations.refused | mock drawn; screen built (s110_gst_registrations); captures not taken |
| Vouchers that record no GSTIN: counted for the dates typed, then recorded as one GSTIN's | gst-registrations.counted, gst-registrations.recorded | mock drawn; screen built (s110_gst_registrations); captures not taken |
| GSTR-1 (and GSTR-3B) of a company with several GSTINs: the stock journals of the month are named as not checked | gst.gstr1-stock-journals | mock drawn; screen built (s110_registrations); captures not taken |
| The GSTIN row of an invoice, note or voucher, and the list of GSTINs on the GST screen | MISSING | built (s110_gstin_choice); no mock state drawn |
