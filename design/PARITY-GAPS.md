# Known gaps between the app and the mock

The current list of differences between the app's captures (`design/app-captures/`) and the mock's
(`design/mock-v2/captures/states/`), audited in round s14 against the code and the captures.
Remove an entry only in the commit that closes it. History lives in git, not here.

Classes:

- **FIX**: still true, the app is wrong or missing something it can do; waits for a round. Since the
  round s32 audit this also covers our own missing features and sources that are public but were
  not read yet.
- **BLOCKED (owner)**: waits on something only the owner can give (an account, an approval).
- **NOT BUILT**: waits on a public source that is missing (the reason names it and the pages checked).
- **LATER (AI)**: an assistant feature. Release 1.0 ships without AI (owner decision of 2026-11-26),
  so nothing is built for it in 1.0; the line says what the later release still lacks (round s32).
- **DELIBERATE**: we differ on purpose; the citation is the help page (`help.tallysolutions.com`,
  read date), the mock line or the rule that decides it. Kept so nobody "fixes" it back.

## Home (`home.*`, `start.recent`)

- **DELIBERATE** the GST cash tile and the IMS nudge read the month of the as-at date from the
  engine (`Api::home_gst`). Without a single regular GSTIN, a 2B file or a supported set-off they
  say why instead of a number; zero records gives no IMS card.
- **DELIBERATE** the GSTR-1 nudge uses the monthly due date, the 11th (CBIC Notification
  83/2020-Central Tax); QRMP dates are not modelled. A GSTR-1 can be recorded as filed since round
  s110, but the nudges do not read that record.
- **FIXED (round s32)** the compare dialog's "Not a duplicate" (button and Alt+D, as the mock's
  `home.nudge-open`): the engine records the decision in the company file (`DuplicateDismissed`,
  listed in the audit trail), rule D-02 skips the pair on Home and in the Review queue from then
  on, and Home says 'Marked "not a duplicate". Rule D-02 will skip this pair.'
  (`Api::mark_not_duplicate`; `ledgerly-api/tests/s9_nudges.rs`,
  `ledgerly-app/tests/s32_not_duplicate.rs`). A pair the rule does not flag is not recorded.
- **FIXED (round s32)** the compare dialog's "Adjust rule" (button and Enter, mock
  `home.adjust-rule`): rule D-02's window (1 to 366 days, 30 by default) and "Narration must
  match" (Yes by default) are stored with the company as audited setting changes, Ctrl+A saves and
  refreshes the nudges, Esc goes back to the comparison. With the narration condition off, the
  nudge, the Review row and the comparison say "same ledger and amount" for a pair whose
  narrations differ, and the rule line names the window (`Api::duplicate_rule`,
  `Api::set_duplicate_rule`; `ledgerly-api/tests/s9_nudges.rs`,
  `ledgerly-app/tests/s32_adjust_rule.rs`).
- **FIXED (round s32)** the compare dialog's "Bank line" row names the statement line a payment
  was confirmed against, "L03, 12 Nov 2026", as the mock does; a bank date with no confirmed line
  keeps "12 Nov 2026 (statement)" (`PaymentRef::statement_line`, from the last confirmed match).
- **DELIBERATE** the mock's first column reads "2 Nov 2026 statement (October)", naming the
  statement by month; statements are not named, so both columns use the line form above.
- **FIXED (round s32)** a bank match in the queue says how long it has waited ("1 h ago" after its
  source, on Home and in the Review queue): the Api counts from the record that stored its
  statement to its own clock, in whole minutes under an hour, hours under a day, then days
  (`ReviewItem::waiting`; `ledgerly-api/tests/w4_review.rs`, `ledgerly-app/tests/w4_review.rs`). A
  possible duplicate (rule D-02) has no age: it is worked out from the books each time, not
  stored.
- **DELIBERATE** review decisions: Y and Ctrl+A accept the row, N and Alt+D hide a bank match for
  the session only, because the engine stores no rejection of a match; feedback is a note, not a
  toast.
- **FIXED (round s32)** N or Alt+D on a possible duplicate in the Review queue records "not a
  duplicate" as Home's Alt+D does, and says so in the same words
  (`ledgerly-app/tests/s32_not_duplicate.rs`, `s11_review_decide.rs`).
- **DELIBERATE** the entry bar says "not connected in this build" where the mock says "runs on this
  computer"; claiming a model that is not there would be a false statement.
- **FIXED (round s32)** a recent GST returns row says its live GSTR-1 detail ("GSTR-1, November
  2026 · 3 sections ready, 1 needs correction"): the engine's sections of the period the screen
  opens with, counted as the screen's tiles count them; the engine's reason when it cannot work
  the return out; nothing for a composition dealer (`palette::gstr1_recent_detail`,
  `ledgerly-app/tests/s9_gst.rs`).
- **DELIBERATE** the palette has no `?` and `+` prefixes, Ask or Draft rows, or "Read a bill photo"
  command in 1.0.0 (owner decision of 2026-11-26: the release carries no AI); the mock's
  `AI_IN_RELEASE=false` drops them the same way, and the legend and placeholder name no `?` or `+`.
- **DELIBERATE** Search vouchers detail says "Number, party, amount or date", which is what the
  search matches (`MatchedOn`); the mock's "Narrations and party names" would be wrong.
- **DELIBERATE** `home.loading` and `balance-sheet.loading` are captured with preset books and a
  held worker, so the shell's open-company answers do not queue behind the hold.
- **DELIBERATE** `start.recent`: the recent list is read from the user's config folder, and the
  sidebar has no review count, because no company is open to ask. The AI chip reads "AI off", as the
  mock's does in 1.0.0.

## Palette

- **FIXED (round s32)** the mock's Import bank statement and Import 2B / IMS JSON commands: the
  first opens bank reconciliation, the second the GST returns, which open on the 2B and IMS tab
  (the mock's `gst:recon-empty`). `ledgerly-app/tests/s32_palette_commands.rs`.
- **LATER (AI)** the mock's Read a bill photo command: the bill reader is an assistant feature.
- **FIXED (round s32)** the mock's Back up now and Check for updates commands, listed where the
  mock's `PAL_CMDS` lists them. Back up now opens Backups and updates and takes the backup as
  Alt+B does, once the screen has read its settings (the mock's `backup.backed-up`: "Alt+B or the
  palette took a backup"); Check for updates opens the Updates tab (`backup.updates-off`), where U
  checks: the palette itself sends nothing. The rows show no key, because Alt+B is bound on that
  screen only.
- **DELIBERATE** Ctrl+E exports any open report, as the help page "How to Export Data"
  (help.tallysolutions.com/export-data-in-tally/, read 2026-11-23) says, though the mock's day book
  key bar has no Ctrl+E; the key bar leaves it out as the mock does.

## Balance sheet and drills (`balance-sheet.*`)

- **FIXED (round s32)** Export offers PDF beside CSV and XLSX (the mock's "PDF, XLSX or CSV",
  index.html:1624; PDF is among the export formats of "How to Export Data",
  help.tallysolutions.com/export-data-in-tally/, read 2026-12-06): a `.pdf` name writes the report
  as printing lays it out, the same bytes as Ctrl+P's PDF, the balance sheet's group view included.
  A report with no print layout yet (stock summary, outstandings and the other
  analysis reports) and the reconciliation statement say so and name CSV and XLSX instead
  (`ledgerly-api/tests/p1_print.rs`, `ledgerly-app/tests/w7_report_worker.rs`).
  Since round s110 a party's overdue bills and its account print as a payment reminder and a
  statement of account (Alt+L).
  Since round s111 the registers and the Cash/Bank Summary print. Their figures are never broken
  over two lines: when the columns do not fit the page the print is refused with the reason, and
  CSV or XLSX is named.
- **DELIBERATE** `screens/audit.rs` (the old auditor window with `TableBuilder`) is not routed by the
  shell: the Audit screen people see is `report_view` with the mock's 34-point rows, so no capture
  uses it. It stays for its own tests.
- **DELIBERATE** F2 says "Period" and opens a from-to editor; the mock says "F2 Date".
- **DELIBERATE** the as-at date is the last voucher date, 20 Nov, where the mock reads its own clock,
  21 Nov (help page "Trial Balance", help.tallysolutions.com/tally-prime/accounting-financial-reports/trial-balance-tally/,
  read 2026-11-21; `navigate::default_period`).
- **DELIBERATE** section and group names are the engine's (decision 2 of the 2026-11-22 parity report).
- **DELIBERATE** the line under the statement keeps the engine's notes; the mock's "Net profit ... Equals
  'Profit to date' on the balance sheet, checked by the engine" and "Difference ..." lines are not drawn:
  the engine has no such check (`ledgerly-reports` computes the P&L net per period and the balance sheet's
  Profit and Loss A/c cumulatively, so the two are equal only for a period from the books' start), and the
  screen must not compute one. Needs an engine check with that scope; until then the line would be a claim
  nothing verified.
- **DELIBERATE** the provisional reason names the item, quantity and voucher the engine gives.
- **LATER (AI)** the voucher view's Audit card shows no attachment: an image reaches a voucher only
  through the bill reader. The product has no attachment of its own (round s32: a search of
  help.tallysolutions.com on 2026-12-06 finds only its document reader, "Docs by Ira", which makes
  vouchers from documents).
- **FIXED (round s48)** the voucher view's Audit card names a voucher saved from a bank line with
  a saved rule's ledger: "Created <date> by <user>, from a bank line by a saved rule." (the mock's
  Audit card corrected in s48: it said "from an AI draft (Bank rule)"). See the bank
  reconciliation section for the rules.
- **DELIBERATE** the capture company (Fictional Traders) is small, so its statement is shorter.

## Profit and loss and report tables (`profit-and-loss.*`, `trial-balance.*`, `outstanding.*`, `stock-summary.*`, `audit.*`)

- **DELIBERATE** the two-sided trading account and profit and loss account follow "How to View Profit
  and Loss Statement in TallyPrime" (help.tallysolutions.com/profit-and-loss-statement-tally/, read
  2026-11-25); the mock draws Income and Expenses and must change to the two-sided form.
- **DELIBERATE** reports open at the last voucher's date, 20 Nov (the Trial Balance page above).
- **DELIBERATE** `audit.unsupported` is a table here: the engine returns an `EditsAfterLock` table;
  capturing the mock's claim would be a wrong picture.
- **DELIBERATE** the audit edit log lists the engine's audit events (Seq, Date, Time, User, Action,
  Object, Reason, Field, Before, After), not the mock's vouchers.
- **DELIBERATE** the integrity certificate is the mock's card (title, one fact per line, no column
  headings, the head hash wrapped in its column) but the facts are the engine's (Result, Events
  checked, Head, First broken event, Checkpoints), not the mock's voucher counts.
- **DELIBERATE** outstanding bills: Overdue names the engine's ageing band ("31-60 days", "Not yet due",
  "Due today"), not a day count (the engine gives bands; the UI never works out a figure); a band past the
  due date is red ink. The lines are grouped by party in the engine's party order, then by bill date, as the
  bill-party report documents (help.tallysolutions.com/docs/te9rel53/Reports/MIS_Reports/BillParty_wise_Outstanding_Report.htm,
  read 2026-11-26). The mock was corrected in round s17 to the same order, bands and footnote.
- **DELIBERATE** the stock summary's subtitle says "quantity and value from the stock engine" since
  the engine values by each item's own method.
- **DELIBERATE** the trial balance names groups as the engine does ("Capital Account", "Duties & Taxes").
- **DELIBERATE** a nil balance is blank, not "0.00 Dr"; a figure the engine could not give says why.
- **FIXED (round s111)** ageing by bill date (F6) on the outstanding reports; the columnar view
  (F8), the extract (Alt+F8) and a print layout on the registers. Sources, read 2026-12-25:
  help.tallysolutions.com/manage-receivables-outstanding-tally-2/ and
  /how-to-work-with-sales-register-in-tallyprime/. OURS, because the pages are silent: the party's
  ledger has no automatic column (its amount is the Amount column); a cell is the net of the
  voucher's lines with its side; automatic columns come in the order ledgers first appear; the
  extract groups by the group a ledger is directly in. **NOT BUILT**: ageing periods of the user's
  own, the inventory-wise extract, Show Profit, the port code and other export details in the
  columnar view, a new column (Alt+C) on a register, a print layout for the outstanding reports.

## Day book (`day-book.*`)

- **FIXED (s21 round F)** a voucher posted by accepting an assistant draft showed "Typed" (the
  posting's actor is the person who accepted). The accept event now names the voucher and its
  feature, so the Origin cell is the mock's AI badge with the reader's words: "Plain-words draft,
  accepted", "Bill photo draft, accepted" (index.html day book, `v.ai + ', accepted'`); the voucher
  view says it came from an AI draft.
- **LATER (AI)** no attachment is stored on a voucher ("Image attached" in the mock). **FIXED
  (round s48)** a voucher saved from a statement line with the ledger a saved bank rule suggested
  shows "Bank rule" as its Origin, a neutral badge as the mock draws it (its live match is a rule
  match; `s48_bank_rules`, `day_book::origin_badge`). The Godavari capture fixture posts every
  voucher by hand, so `day-book.month` shows no AI badge where the mock has two (PY/0315, PB/0141);
  the badge is tested in `s21_ai_drafts::an_accepted_draft_shows_its_reader_as_the_day_book_origin`
  and the `day_book::origin_badge` unit test. Round s32 audit: an image comes only from the bill
  reader (LATER (AI), see the voucher view's Audit card above).
- **LATER (AI)** Ctrl+I Origin: the original proposal is not opened from the day book (the mock's key
  bar no longer offers it; there is no assistant in the release).
- **MATCHES** (round s30) an invoice is listed at what its party owes (SI/0412: 1,53,500.00), as the
  mock's `vTotal` and the product's help do ("the entry for Rs 80,000 against" the party,
  <https://help.tallysolutions.com/day-book-tally/>, read 2026-12-05). It was the sum of the debit
  lines before, 1,53,500.30 with the round-off's 0.30.
- **DELIBERATE** a non-regular status is a badge in the Origin cell; the mock has no Status column.
- **DELIBERATE** the month view keeps the cursor on the voucher it was on (`replace_report`).
- **DELIBERATE** F2 offers the shown day and Alt+F2 changes the period: the TallyPrime page
  (help.tallysolutions.com/track-purchases/, read 2026-11-26) says F2 changes the date and Alt+F2 the
  period, and says nothing of a day after the current date.
- **DELIBERATE** the empty state's four buttons sit centred in the card; the mock's sit at the left.

## GST returns (`gst.*`)

- **DELIBERATE** the GSTR-3B key bar stays "1 2 3 Tabs, Esc Back": the engine has no GSTR-3B JSON
  and the tab has no openable rows, so J/K, Enter and Ctrl+E would be dead keys (Ctrl+E is shown
  disabled). Re-checked 2026-11-26: help.tallysolutions.com/tallyprime-json-file-gstr-3b/ and
  /file-gstr-3b-offline-tool/ describe the export and upload steps but not the file's schema, and no
  GSTN-published schema for the GSTR-3B offline-tool JSON was found (only third-party descriptions),
  so no writer is built (rule A5: no shape without a source).
- **FIX** set-off: interest and a late fee are not worked out in the payment of tax (the texts are
  public; none was read for a rate and a day count). Rule 86B's cap is `Unsupported` in a month
  that has cess liability, in a quarter over the limit, when an exception that matters is not
  answered and when clause (f) is answered yes. The mock's capped and refused states of
  `gst.gstr3b-payment-answers` have no app capture (no sample company has a month over Rs 50 lakh),
  and their Hindi words are unreviewed.
- **DELIBERATE** set-off uses only the credit the user accepted in IMS, less what table 4 takes
  off; credit that is only deemed accepted is treated as not used and is labelled so. The GSTN IMS
  FAQ (tutorial.gst.gov.in/userguide/returns/FAQ_IMS_Dashboard.htm, FAQ 10, read 2026-12-06) says a
  "No Action" record is deemed accepted when GSTR-2B is generated. The electronic credit ledger's
  opening balance and the Rule 86B answers are typed by the user (Alt+Y on GSTR-3B, round s70), and
  the balance is never carried to the next month by itself.
- **DELIBERATE** the IGST-credit split between CGST and SGST uses a least-cash policy, which Circular
  98/17/2019-GST allows but does not require (the order across heads is law: CGST Act s.49(5), 49A,
  49B, Rule 88A).
- **DELIBERATE** the app shows a Cess column the mock lacks, and six notes beside the table where
  the mock has four.
- **NOT BUILT** the GSTR-2B JSON shape is `pending observed` (rule A5): no public GSTN schema was
  found; the parser keeps its `items[]` shape.
  Round s32 audit: Re-checked 2026-12-06: the GSTN GSTR-2B manual
  (tutorial.gst.gov.in/userguide/returns/Manual_gstr2b.htm) and a web search found no published
  field-level schema; the JSON is downloaded behind the portal sign-in.
- **FIXED (round s32)** the 2B tab says that a record with no IMS action is deemed accepted, in the
  mock's words (GSTN IMS FAQ, tutorial.gst.gov.in/userguide/returns/FAQ_IMS_Dashboard.htm, FAQ 10,
  read 2026-12-06: "No Action" records are deemed accepted at GSTR-2B generation;
  `look::IMS_NOTE`, `ledgerly-app/tests/w2_gst_look.rs`).
- **NOT BUILT** the 2B tab's amendment line: the same FAQ (13 and 16) gives the rule (the action on an
  amended record prevails, and an amendment resets the action), but how a 2B file carries an
  amended record needs the 2B JSON's shape, whose schema is not published (line above).
- **NOT BUILT** Re-apply masters and Export IMS action file: the shell takes neither request, so the
  buttons are not drawn. Read 2026-11-26: help.tallysolutions.com/upload-ims-inward-invoices/ documents
  only an online upload (Alt+Z, All GST Options, Upload IMS Inward Invoices; Ctrl+B filters; S Send
  (Online)); no page read describes an offline IMS action file or a "Re-apply masters" action, and the
  mock has no such button, so nothing is built and nothing is drawn.
  Round s32 audit: Re-checked 2026-12-06: GSTN's "Advisory for IMS Offline Tool"
  (tutorial.gst.gov.in/downloads/news/advisory_on_ims_offline_tool_23rd_april_2026.pdf, found by
  search, not downloaded) describes an offline tool that writes the action file, and the IMS FAQ
  names no file format; no schema for the file is published, so no file is written.
- **DELIBERATE** the 2B tab's "Mark GSTR-3B filed" button and stacked IMS cell: the mock has no way
  to record a filing.
- **DELIBERATE** GSTR-1 by section with a side card, a folded voucher table and the agreement line
  (index.html:1673-1676; offline tool worksheets, help.tallysolutions.com/file-gstr-1-using-offline-tool/,
  read 2026-11-25).
- **DELIBERATE** a Cess column on GSTR-3B, our own words under "What happens next", the period month
  picker (Alt+F2), the bucket filter on the tiles, and Export JSON disabled off GSTR-1: the engine
  works out cess and a figure is never dropped; the mock's sentences claim things the app does not do.
- **FIXED (round s39)** a quarterly (QRMP) filer's GST returns are quarters: the screen reads the
  company's filing frequency (`Api::gst_filing`, set in setup or on the unpaid-bills screen) when
  it loads, widens the month the shell opens to its quarter, lists the four quarters in the period
  picker ("October to December 2026") and says "quarterly" in the subtitle (GST portal QRMP FAQ,
  tutorial.gst.gov.in/userguide/returns/FAQs_change_profile.htm, read 2026-12-07: "both Form GSTR-1
  and Form GSTR-3B will be required to be filed at quarterly frequency"; quarters April to June ...
  January to March). Test `crates/ledgerly-app/tests/s39_gst_quarterly.rs`. App capture of the
  mock's `gst.gstr1-quarterly` in three themes (round s40, capture fixture `GodavariQuarterly`).
- **NOT BUILT** a due date for a quarterly GSTR-1 (the FAQ above gives only the Invoice Furnishing
  Facility's 13th, so no due date is shown for a quarter), and the Invoice Furnishing Facility for
  the first two months of a quarter.
- **DELIBERATE** the capture company's GSTIN and figures differ from the mock's Godavari Drip; the
  sample's GST ledgers are one per head and its GSTINs use the fake PAN pattern `ZZZZZ####Z`.

## GST engine coverage (s23)

Sources for this section are cited in `crates/ledgerly-gst/packs/rcm.toml` and the module docs;
notifications were read on CBIC's tax information portal on 2026-11-27.

- **FIXED (round s45)** reverse charge from 1 October 2019 to 17 July 2022: the class index of
  `packs/rcm.toml` now starts on 1.10.2019 (22/2019-CT(R)). sl.1 before 18.7.2022 reads "GTA, who has
  not paid central tax at the rate of 6%" (22/2017-CT(R); IT: 12%), so a GTA invoice at 12% is forward
  charge and one at another rate is Unsupported; sl.5AA (residential dwelling) is absent before
  18.7.2022; sl.15 reads as clarified by 29/2019-CT(R) from 1.10.2019 (Circular No. 130/49/2019-GST
  para 6). Read 2026-12-07 on CBIC's and the GST Council's sites (URLs in the pack header). Tests:
  `s23_rcm_classes.rs` "before_18_july_2022_*", `renting_a_*_before_18_july_2022_*`,
  `renting_a_cab_from_1_october_2019_*`.
- **FIXED (round s66)** reverse charge from 22 August 2017 to 30 September 2019: the class index
  of `packs/rcm.toml` starts on 22.8.2017, when 22/2017-CT(R) gave sl.1 its 6% words and made an
  LLP a partnership firm (Explanation (e)). The built classes read on each date as the
  notifications then stood: GTA, legal (before the corrigendum of 25.9.2017 an individual
  advocate's representational services or a firm of advocates' legal services, which the mark
  declares), arbitral tribunal, sponsorship and the goods of 4/2017-CT(R) from 22.8.2017; raw
  cotton from 15.11.2017 (43/2017-CT(R)); security services from 1.1.2019 (29/2018-CT(R)); no cab
  rental before 1.10.2019 (22/2019-CT(R)). The classes added in that time that the books cannot
  identify (sl.5A, 10, 11, 12, 13, 5B and 5C) are as in the DELIBERATE line below. From 1.2.2019
  a purchase from an unregistered supplier that no class lists is not reverse charge (s.9(4) as
  substituted by Act 31 of 2018). Read 2026-12-09 in the GST Council's copies of 13/2017-CT(R) and
  its corrigendum, 22/2017, 33/2017, 3/2018, 15/2018, 29/2018 and 05/2019-CT(R), 8/2017-CT(R) with
  38/2017, 10/2018, 12/2018 and 22/2018-CT(R), and 7/2019-CT(R) (gstcouncil.gov.in; the list and
  what each says are in the pack header). Integrated tax: 34/2017, 3/2018, 16/2018, 30/2018 and
  05/2019-IT(R) read 2026-12-09 (CBIC's tax information portal and cbic-gst.gov.in); each reads as
  its CT(R) twin, and 30/2018-IT(R) sl.16 (security services) has the words of 29/2018-CT(R) sl.14.
  Tests: `s23_rcm_classes.rs` from `before_1_february_2019_*` on.
- **NOT BUILT** reverse charge before 22 August 2017, and from then to 31 January 2019 a purchase
  from an unregistered supplier that no class lists (or that a class lists for other recipients
  than the company): each is Unsupported with its reason. Before 1.2.2019 the original s.9(4) put every such purchase under reverse charge. 8/2017-CT(R) exempts
  the central tax on intra-State ones (up to Rs 5,000 a day from all unregistered suppliers until
  12.10.2017, then without a limit until 30.9.2019), but the State tax exemptions (each State's
  own notification) and the integrated tax one (IGST Act s.5(4)) were not read, and charging the
  central tax alone would be a wrong number. Before 22.8.2017 sl.1 had no 6% words and an LLP was
  not yet a partnership firm for sponsorship.
- **DELIBERATE** reverse-charge classes whose supply the books cannot identify: 13/2017-CT(R) sl.5 and
  5A (government services, any SAC), 5B and 5C (TDR, FSI and long-term lease to a promoter), 6
  (director's services: no SAC), 7 (insurance agent: SAC 997161 also covers brokers), 8 (recovery
  agent: no SAC read), 9 and 9A (copyright: the 99733 codes do not split music, art and literary
  works), 10 (RBI Overseeing Committee), 11 (DSAs), 12 (business facilitator), 13 (business
  correspondent agent) and 16 (securities lending); IGST sl.1 (import of services: the engine refuses
  an overseas supplier); s.9(4) for promoters (Notification 7/2019-CT(R), not read); goods of
  Notification 4/2017-CT(R) sl.5 (lottery: no tariff entry), 6 (used vehicles, seized and old goods,
  waste and scrap from the government) and 7 (Priority Sector Lending Certificates), whose column (2)
  reads "Any Chapter", so no HSN can select them (and 36/2017, 11/2018 and 19/2023-CT(R), which made
  and changed them, were read only in the West Bengal Finance Department's consolidated chart). The
  other goods entries (sl.1 to 4A, 8, and 2A, 3B, 3C and 9 of 04/2026-CT(R) from 1.11.2026) are
  built since s25, cited in the pack header; an HSN shorter than a notified tariff item (1404 against
  1404 90 10) is Unsupported. A voucher marked reverse charge for one of these is
  Unsupported ("the rule pack says it is not", with the reason in words since s24), never charged.
  The purchase screen shows that refusal for a goods item set "Applicable for Reverse Charge"
  (`purchase.reverse-charge-item`); Ctrl+A saves nothing and says why.
  Round s32 audit: the books cannot tell these supplies apart (a SAC that covers other services, or
  none), so building them would tax supplies by a guess, a wrong number.
- **DELIBERATE** for a class whose conditions the books cannot check (an advocate, an arbitral
  tribunal, a supplier that is not a body corporate, a passenger vehicle with fuel), the user's
  reverse-charge mark declares them, as the product's "Applicable for Reverse Charge" does
  (help.tallysolutions.com/tally-prime/gst-reverse-charge-transactions/india-gst-inward-supply-rcm-tally/,
  read 2026-11-27). Unmarked, a registered supplier's invoice that charges tax is taken as the
  supplier's forward charge; unmarked with no tax charged is Unsupported.
- Built in s23: "Applicable for Reverse Charge" on the stock item and on the service ledger's GST
  details, and per purchase with F12 on the purchase screen, which sets it for that purchase alone
  (help.tallysolutions.com/gst-reverse-charge-mechanism/, read 2026-11-29). A marked purchase posts
  no tax (the supplier charges none); the invoice answer carries the tax the company owes from
  `rcm.rs`, which the screen shows in a box of its own ("You pay under reverse charge"), and the
  saved voucher is in 3.1(d). Only a purchase is marked; a sale or a note never is.
- **DELIBERATE** the purchase screen asks a "Supply date" after the lines, and only on a purchase
  marked reverse charge. The product's page (above) shows no such field. Under reverse charge the
  time of supply follows CGST Act s.12(3) and s.13(3) (the receipt or the payment, or the 31st or
  61st day after the supplier's invoice), which the voucher date does not give, so an
  empty supply date is not filled in: the screen shows the engine's refusal ("set the supply date:
  under reverse charge it follows s.12(3) and s.13(3) and cannot be taken from the voucher date")
  and Save is off. Never a wrong number outranks matching the screen.
- Built in s76: the liability journal and its payment. A new Journal offers the Stat Adjustment
  (Alt+J, "Increase in Tax Liability & Input Tax Credit"): the card shows the month's tax in 3.1(d),
  what is already raised and what is left, and fills a journal that debits and credits each tax
  ledger (page above, and
  help.tallysolutions.com/india-gst-inward-supply-from-unregistered-dealers-rcm-tally/, both read
  2026-12-20). A new Payment offers the Stat Payment (Ctrl+F) for a return month that starts as the
  month before the date (help.tallysolutions.com/tally-prime/india-gst/tax-payment, read
  2026-12-20) and fills the tax still due. Both are marked with their return month, so a month is
  not raised or paid twice; 3B still reads the tax owed from the purchases.
- **NOT BUILT** the liability journal of a month whose reverse-charge credit is partly blocked: the
  pages read give no ledger or side for the blocked part, so the card refuses the month and says so.
- Built in s77: a company with several tax ledgers for a head (input and output ledgers, or one per
  rate). The product has the user select the tax ledgers on each voucher
  (help.tallysolutions.com/tally-prime/gst-regular-sales/gst-sales-tally/ and
  .../gst-purchase/gst-purchases-tally/, read 2026-12-20) and the pages read say nothing of filling
  them in, so the invoice and the two reverse-charge cards ask, for each head and rate that several
  ledgers fit, and never guess from a name. One ledger for a head is used as before.
- **FIXED (round s110)** a company with no tax ledger for a head: the invoice
  names the missing CGST, SGST/UTGST or IGST ledger and creates it after a Yes. A new company
  starts with none, as the product's user makes them
  (<https://help.tallysolutions.com/set-up-tax-ledgers-for-gst>, read 2026-12-21).
- **FIXED (round s110)** a party whose registration is not set was shown as
  Unregistered (B2C). The invoice now says it is not set and Ctrl+Enter opens the ledger; the
  returns hold the sale back and name the ledger.
- **FIXED (round s78)** an imported GST tax ledger keeps its head and rate: the XML import, the live
  pull and the pull again read `TAXTYPE`, `GSTDUTYHEAD` and `RATEOFTAXCALCULATION`
  (`stock::ledger_tax`, where the public sources of the values are listed), `SGST/UTGST` is settled
  by the company's State, and the export writes them back. A spelling no source lists leaves the
  ledger plain with a note, and a type already set here is kept. The tag values are `pending`: the
  sources are public captures, not the product's own documentation.
- **FIXED (round s78)** a voucher of the XML file whose tax differs from the engine's is posted as
  the file has it, with a warning naming the head and both amounts. GSTR-1 lists a voucher with no
  stored GST block whose posted tax differs as a mismatch, and GSTR-3B names it and does not count
  it (`posted_tax.rs`); no difference is tolerated, because no source gives a tolerance. An
  imported taxable voucher with no GST tax line is named the same way (round s79).
- **FIXED (round s79)** an imported voucher keeps its place of supply, supplier reference,
  reference date and reverse-charge mark (`supply.rs`, read by the file import and the live pull;
  the pull fetches them). Tags, read 2026-12-20: `PLACEOFSUPPLY`, `REFERENCE`, `REFERENCEDATE`
  (github.com/Accounting-Companion/TallyConnector, `Models/Base/Voucher.cs`) and the voucher's
  `GSTOvrdnIsRevChargeAppl` (<https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>,
  read as the upper-cased tag with `Yes` / `No`; **pending** an observed capture). A State name is
  read as a ledger's `LEDSTATENAME` is; one that is not an Indian State leaves the field empty,
  with a note, and stays among the voucher's other tags. A missing tag leaves the field empty:
  no public page read says what the other program takes when it is absent, so nothing is guessed
  from the party. A pull again keeps a value set here and takes a missing one from the export.
  A computable imported voucher (a sale whose tax agrees) now has its GST block stored and is
  counted in GSTR-1 and GSTR-3B; a purchase under reverse charge, one as plain Dr/Cr lines and one
  from a composition supplier stay unsupported in the tax computation and are named, never refused
  at import.
- **FIXED (round s86, in part)** an imported duty ledger of type TDS or TCS keeps its type of duty
  (file import, live pull, pull again, XML export): `TAXTYPE` takes the display strings `TDS` and
  `TCS` (`CommonENums.cs` in github.com/Accounting-Companion/TallyConnector, read 2026-12-20).
  A type already set here is kept under "modify" and on a pull again. A TDS or TCS rate in the
  file is not kept (it comes from the nature), and a GST head beside a TDS or TCS type leaves the
  ledger plain.
- **NOT BUILT** (no source gives the values) an imported TDS ledger's nature of payment and role,
  an expense ledger's "Is TDS Applicable" and nature, a party's deductee type and "Is TDS
  Deductable", and TCS nature of goods and collectee type are not imported; a note names the ledger
  and what to set. Read 2026-12-20: the Ledger table of
  <https://cdn.cdata.com/help/HTK/jp/tableau/pg_table-ledger.htm> lists `TDSRateName`,
  `IsTDSApplicable`, `TDSDeducteeType` and `TCSApplicable` as columns, and
  <https://help.tallysolutions.com/download-sample-excel-files-with-data-for-import/> maps the
  ledger's "Nature of Payment/Goods" to "TDS Rate Name"; the live pull asks for `TDSRateName` and
  `IsTDSApplicable` to name them in the note (spelling pending an observed capture). No page read
  shows a value of either tag, a tag for a party's "Is TDS Deductable" or for a nature of goods, or
  the spelling of a deductee type. The natures are named for the 2025 Act on
  <https://help.tallysolutions.com/tds-nature-of-payment-income-tax-act/> (read 2026-12-20), not
  for the 1961 Act, and several of its names cover more than one of this program's natures
  (technical fees with royalty on films and call centres, and the "cash or kind" variants), so no
  value is matched to a nature without a captured file. Roles are also kept as settings keyed by
  the ledger's number, which a pull again renumbers, so they need their own route.
- **NOT BUILT** a dated history of the item's or ledger's reverse-charge flag (whether the
  product dates it, as it dates GST rate details, was not read): a change applies to every
  purchase entered after it, and a saved purchase keeps the mark it was saved with.
- Built in s24: the accounting product's XML import and live pull read "Applicable for Reverse
  Charge" on a stock item (`IsReverseChargeApplicable` of GST Details, TallyPrime Release 3.0
  "Schema Changes in GST Details", help.tallysolutions.com/what-are-the-changes-in-xml-tags/, read
  2026-11-29; written `ISREVERSECHARGEAPPLICABLE` inside `GSTDETAILS.LIST`, a spelling derived from
  the storage name, pending an observed export). Dated GST details that disagree on it refuse the
  item. Neither page says what a missing flag means, so it is never taken as No: a new item with a
  rate whose GST details leave it out is refused (an exception in the file import, the whole live
  pull); one with no rate here (details from its stock group) is created with a note naming the
  flag, and prices nothing until its rate and flag are set; an item the company already holds
  keeps its own flag under Modify with New Data and a pull again.
  Under Modify with New Data every item field the file leaves out stays (round s110).
- **FIXED** (round s48) a ledger's GST details from the XML import and live pull. The same page
  (help.tallysolutions.com/what-are-the-changes-in-xml-tags/, read 2026-12-07) lists
  `GSTNatureofTransaction`, `Taxability` and `IsReverseChargeApplicable` among the common GST
  Details a Ledger holds; they are read from the ledger's `GSTDETAILS.LIST` as for an item
  (taxability, IGST rate on the `Any` state, HSN/SAC, "Applicable for Reverse Charge", and the
  nature as `GSTNATUREOFTRANSACTION`, spellings derived, pending an observed export), for new
  ledgers, under Modify with New Data and in a pull again (which keeps the company's details when
  the export gives none) (`ledgerly-api/tests/s48_import_ledger_gst.rs`, `s24_import_rcm.rs`). A
  ledger marked reverse charge Yes now comes in marked instead of being refused. As for an item,
  a flag the details leave out is never taken as No: such a ledger comes in without its GST
  details, with a note naming the flag. The live pull now fetches the ledger's `HSNDetails.*`
  beside its `GSTDetails.*` (`ledgerly-tally-xml` request.rs).
- **DELIBERATE** the books keep one undated GST classification per ledger, so a ledger whose
  dated GST details differ comes in without them, with a note, rather than with a rate on the
  wrong dates; one taken from its group, taxable without its IGST rate, or Exempt, Nil Rated or
  Non-GST, also comes in without them, with a note (only Taxable with its rate is read, as for an item). Such a ledger marked
  reverse charge Yes is still refused, so its mark is never lost. Stock group and account group
  GST details are not read; an item or ledger whose GST details come from its group has no rate
  here, and its tax is refused until it is set.
- **NOT BUILT** (no source gives the values) the reverse-charge override on a voucher's entries in
  the XML import or live pull (`GSTOvrdnIsRevChargeAppl`, same page): only the tag on the voucher
  itself is read, and only a plain `Yes` or `No` (round s79, above); any other value leaves the
  voucher unmarked with a note naming it. The tag on an entry is not read, and the voucher keeps
  the tax lines the other program wrote. Round s65: Two product pages name the tag, both read
  2026-12-09: the XML tags page (help.tallysolutions.com/what-are-the-changes-in-xml-tags/) lists
  it under the voucher's inventory and ledger entries with the type String, and the GST schema page
  (help.tallysolutions.com/gst-schema/) lists it by name alone among the voucher's methods. Neither
  says which values it takes or what each means. Reading it would mean guessing its values, so an
  entry's tag stays unread until a page gives them.
- **DELIBERATE** the spreadsheet import has no column for a purchase's reverse-charge mark or
  supply date, so a purchase through a ledger set "Applicable for Reverse Charge" is an exception
  ("enter it on the purchase screen"), never saved unmarked. A stock item from a sheet has no GST
  details (no HSN, rate or reverse-charge flag); tax on a purchase of it is refused until they are
  set on the item form, where the flag sits beside them.
- Built in s23: the zero-rated choice comes from the sales ledger's nature of transaction, as the
  accounting product records it (help.tallysolutions.com/supplies-to-sez-gst/ and
  help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/,
  read 2026-11-29). The ledger master's GST details offer "Nature of transaction": System Inferred,
  Exports Taxable, Exports – LUT/Bond, Sales to SEZ – Taxable, Sales to SEZ – LUT/Bond. Exports
  Taxable and Sales to SEZ – Taxable are with payment of IGST, the two LUT/Bond natures without,
  and System Inferred is with payment for an SEZ unit (the SEZ page uses it for taxable SEZ
  sales) and gives no choice for an export. A sale takes it from the ledgers it posts to and does
  not ask it; voucher tax, GSTR-1 6A/6B, GSTR-3B 3.1(b) and the e-invoice read it (IGST Act s.16(3)
  as substituted by the Finance Act 2021). With no nature set, the engine says the choice is needed
  (s.16(3)); it is never defaulted. Two ledgers with different natures, a nature that does not fit
  the party (an export nature on an SEZ unit, say), or a `gst_supply_option` key from imported data
  that disagrees with the ledger is Unsupported (`ledgerly-gst/tests/g6_classify.rs`,
  `ledgerly-app/tests/s23_export_invoice_screen.rs`, mock `masters.export-sales-ledger` and
  `sales-invoice.export`).
- **BUILT** (round s111) exempt or nil-rated goods or services exported, or supplied to an SEZ, are
  zero-rated without payment, whatever the ledger's nature says: IGST Act s.16(1) and (2), CBIC
  Circular 125/44/2019-GST para 49 (no LUT or bond), Tables 6A and 6B "with or without IGST"
  (Notification 26/2022-CT), all read 2026-12-25. An invoice with taxable lines on payment of IGST
  and exempt lines is refused in GSTR-1. The e-invoice of such a supply is refused (a bill of
  supply). **NOT BUILT** the two natures as names of their own (the import leaves them out with a
  note).
- **NOT BUILT** the other natures the product lists for purchases and domestic sales, and the
  per-voucher override of the nature on the GST Rate and Related Details screen
  (help.tallysolutions.com/generate-e-invoices-for-export-transactions/).
- **FIXED** (round s48) the accounting product's XML import and live pull read a ledger's nature
  of transaction (above); a nature the books do not hold, or dated natures that differ, is left
  out with a note, so a sale through the ledger asks the choice (s.16(3)).
- **FIXED (round s80)** the spreadsheet import and the XML export carry GST details. A ledger row
  of a sheet may map Taxability, Rate, HSN, Nature and Reverse Charge columns; a bad value or a gap
  (a taxable row with no rate) is an exception on that row, and a blank Nature leaves a sale to
  ask the choice (s.16(3)). The product's help pages on mapping templates and on importing with any
  Excel file (help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/ and
  /import-data-using-any-excel-file/, read 2026-12-20) name no GST column, so the column set is
  our own. The migration check creates no ledger (it compares figures after a pull), and a pulled
  ledger already reads its nature (round s48). The XML export writes a taxable ledger's rate, HSN
  or SAC, nature and reverse-charge mark, and units, stock groups, godowns and stock items with
  HSN or SAC and dated rates and the mark (`ledgerly-api/tests/s80_export_gst.rs`,
  `s80_sheet_ledger_gst.rs`). Still left out, and listed by name in the export: a ledger
  classification or item rate history that is not taxable at a rate (the import reads only
  taxable entries; the labels of the other taxabilities are not sourced), an item's reverse-charge
  mark with no dated rate, an item in batches or valued at standard cost (left out whole), the
  alternate unit, price lists, bills of materials and ineligible-ITC setting of an item, a unit's
  quantity code, and the CGST and SGST halves of a rate (the import reads the IGST rate). Dates:
  the books hold one undated classification per ledger, so a ledger is written with no
  applicable-from date. The spellings inside `GSTDETAILS.LIST` are derived, `pending` an observed
  export. A stock item row of a sheet carries HSN or SAC, taxability, rate, applicable-from date and
  reverse-charge mark (round s81, `ledgerly-api/tests/s81_sheet_item_gst.rs`): the help pages on
  importing with Excel files (read 2026-12-20) name no stock item column, so the column set is
  our own; the item screen offers no default date for a dated rate, so a row with a taxability
  and no date is an exception and no date is assumed. The preview lists the values a ready row
  would set when a GST column is mapped. Not done: an item row sets one history entry, so a later
  rate for an existing item still has to be entered on the item.
  Since round s110 the list also names opening bills, credit limits, voucher type settings,
  workings, and records that are no master or voucher.
  The item form takes it as a new dated row (round s110).
- Built in s23: the GSTR-1 6A row carries the port code and the shipping bill number and date the
  sale records (`export_port_code`, `export_shipping_bill_no`, `export_shipping_bill_date`), as the
  GSTN manual's 6A Exports tile takes them
  (tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm, read
  2026-11-28); a number without its date, or the reverse, needs correction
  (`ledgerly-gst/tests/g8_gstr1.rs`).
- **FIXED (round s67)** exports of services in voucher tax and GSTR-1: a service line (HSN 99)
  to a party outside India whose sale states its place of supply under IGST Act s.13 is outside
  India (`export_service_place` = `outside_india`; the screen's "Service place of supply") is an
  export of services (s.2(6)), zero-rated (s.16(1)(a)), IGST on payment or none under LUT as the
  Exports nature says, and a 6A row with no shipping bill. In India, both statements at once, or
  none is refused with the reason; the statement on a party not outside India is refused (s.13(1)).
  Law read 2026-12-09 on the CBIC tax information portal (IGST Act s.2, s.7, s.13): s.13(8)(b),
  an intermediary at the supplier's location, was omitted by s.157 of the Finance Act 2026 with
  effect from 30-3-2026 (the portal's footnote; the gazette PDF did not render as text in the
  pane). The product's e-invoice export page (help.tallysolutions.com/generate-e-invoices-for-export-transactions/,
  read 2026-12-09) documents no s.13 question for a service to a foreign party; ours asks
  because the sub-section is the supplier's call and a wrong answer zero-rates a taxable supply.
  Not derived, the supplier's declaration as for goods: which s.13 sub-section applies, payment
  in convertible foreign exchange (s.2(6)(iv), received after the invoice) and the distinct-person
  test (s.2(6)(v)). A service whose place of supply is in India (s.13(3), (4), (5), (8), or an
  intermediary before 30-3-2026) stays refused: its tax head is not worked out
  (`ledgerly-gst/tests/g6_classify.rs`, `g4_compute.rs`, `g8_gstr1.rs`,
  `ledgerly-app/tests/s23_export_invoice_screen.rs`; mock `sales-invoice.export-service`).
- **FIXED (round s67)** deemed exports (6C) can be recorded: the returns already took a deemed
  export (GSTR-1 B2B type `DE`, GSTR-3B 3.1(a), GSTR-9 4E; g6, g4, g10 tests), but nothing in the
  app or the import could declare one. A sales ledger's nature of transaction now offers "Deemed
  Exports Taxable" and "Intrastate Deemed Exports Taxable", the product's labels (GSTR-1 data
  capture page, help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/,
  read 2026-12-09: their sales are B2B invoices of type Deemed Exp), and the XML import and live
  pull read them. A sale through one to a regular registered party is a deemed export (CGST Act
  s.147); to any other party it is refused. The taxes follow the place of supply (IGST Act ss.7
  and 8) whichever of the two natures names it: the page does not say the label decides them
  (`ledgerly-gst/tests/g6_classify.rs`, `ledgerly-api/tests/s48_import_ledger_gst.rs`; mock
  `masters.deemed-export-sales-ledger`).
- **NOT BUILT** the natures "Deemed Exports Exempt", "Deemed Exports Nil Rated" and their
  Intrastate forms: the import leaves them out with a note, and a sale through such a ledger asks
  for the choice. No page read says how an exempt deemed export is reported.
- **FIXED (round s73, no capture yet)** the Rule 37 reversal in GSTR-3B table 4(B)(2): the reversals
  whose return is the period, whole or refused with the reasons; 4(C) and the payment of tax are
  after it. The reclaim is shown as information, in neither 4(A)(5) nor 4(D)(1), as Rule 37(2)
  names no return. When 4(B)(2) is refused the payment uses the credit before it and says so on
  GSTR-3B; Home's cash payable uses the same figure without that line. A reversal over the month's
  credit leaves 4(C) and the payment not worked out.
- **PARTLY BUILT (round s99)** GSTR-3B table 3.1.1(ii) and the e-commerce operator. A party ledger
  can be marked as an operator with its GSTIN, and a sale names the operator and the section (CGST
  Act s.52 or s.9(5)); the choice is the user's. A s.9(5) sale of services is in 3.1.1(ii) only, net
  of credit notes, and is out of 3.1(a) and 3.2 (GSTN advisory on s.9(5), read 2026-12-20); a s.52
  sale stays in 3.1(a). 3.1.1(ii) is GSTR-1 Table 14(b), and a sale or note GSTR-1 does not place
  refuses the working naming it. NOT BUILT: 3.1.1(i) and Table 15 (the operator's own side; nothing
  is worked; since round s110 the company can record that it is an operator, which only GSTR-9
  reads), the portal comparison of 3.1.1(ii), sales of goods under s.9(5) (refused), and the GSTR-1
  file of a month that has Table 14 (no source read gives its keys; the table is on the screen). A
  s.9(5) sale (and a credit note on it) now posts no output tax and debits the party the taxable
  value, because the operator pays the tax and issues the invoice (Circular 167/23/2021-GST answer
  10, read 2026-12-20); the tax is still worked out for Table 14(b). A s.52 sale's Table 14(a) row
  includes its exempt, nil-rated and non-GST lines with no tax (notification 26/2022-CT: "any table
  from 4 to 10"). A debit note on a sale through an operator is named and holds Table 14 back (no
  outward debit note is placed). Whether the seller's own invoice number belongs in Table 13 for a
  s.9(5) supply is not settled by a source read (the circular says the operator issues the invoice
  for restaurant service); it is counted for now. From September 2024 3.1.1(ii) and a Table 14 row
  below zero are given (round s111; manual "Create and Submit GSTR-3B" step 8.2(b), and note 21.5.1
  of the GSTR-1 manual, read 2026-12-25). For Table 14 itself that is a reading: the note is on its
  amendment table 14A.
- **BUILT** GSTR-3B 4(B)(2), 4(D)(1) and 4(D)(2) (rounds s91 to s93 and s95); the sources and choices are in the module docs of `ledgerly_gst::gstr3b` and
  `ledgerly_gst::itc_adjustment`. A reversal under s.16(2)(b) or (c), or another reason, and its
  reclaim are a Journal marked on the Alt+J card: 4(B)(2), then 4(A)(5) and 4(D)(1), with a running
  balance per head, so a reclaim above it is refused. A purchase line's ineligible mark may carry a
  reason, set with Alt+I on the purchase screen: blocked stays in 4(A) and 4(B)(1); time limit and
  place of supply go to 4(D)(2) only, as does a purchase charged CGST and SGST whose place of
  supply is another State. Table 3.2 lists supplies to UIN holders (round s74) and table 5 row (a)
  holds purchases from composition suppliers (round s75).
- **FIX** what is still open in GSTR-3B tables 4, 5 and 5.1, each our own feature: (1) **FIXED
  (round s110)** the s.16(4) limit is worked out from dates: a purchase whose
  supplier's invoice is past it goes to 4(D)(2) without a mark, one the dates do not settle is
  refused by name, and one with no supplier invoice date is counted as in time; (2)
  the ineligible mark on an
  as-voucher entry, on the payment, receipt and journal screen (it refuses to open a voucher that
  carries one) and in the sheet import, a reason set on a master or the company, and the yes/no
  setting on the group forms; (3) an input credit journal made by hand on a plain journal, or
  imported (no public sample shows its tags), is not seen, as the marks come only from the card;
  (4) exempt or non-GST lines of a purchase routed to reverse charge are not in table 5.
- **NOT BUILT** in GSTR-3B tables 4, 5 and 5.1, for want of a source: interest under s.50 (table
  5.1) and ISD credit notes; a reclaim entered against a Rule 37 reversal (Rule 37 is worked out
  from the unpaid bills and the help, help.tallysolutions.com/gstr-3b-report/, does not say how an
  entered one is kept from counting twice, so what can be reclaimed is an information line); a
  reversal above the credit of the return (how the portal treats a negative 4(C) was not read, so
  table 4 is `Unsupported`); an invoice whose rounded tax differs from the sum of its eligible and
  ineligible parts (no rule says how it is split; table 4 is `Unsupported`); a debit note, or a
  reverse-charge purchase, that touches 4(D)(2) credit; an inter-State purchase from a composition
  supplier (the product lists it as an exception to correct,
  help.tallysolutions.com/purchase-composition-dealers-interstate/, read 2026-12-20); and the
  taxable value of a purchase from an unregistered shop, which no source puts in a row of table 5.
- **DELIBERATE** the input credit journal credits the tax ledgers for a reversal and debits them
  for a reclaim: ordinary double entry, since the product's pages list the two sides in opposite
  orders; and the voucher date decides its return, as a separate effective date is not modelled.
- **NOT BUILT** a GSTR-3B JSON file (re-checked 2026-12-06: a search of the GSTN tutorial site and the
  product's help, help.tallysolutions.com/file-gstr-3b-offline-tool/, found the offline utility's
  steps and no published schema): GSTN publishes no JSON schema for it that could be read. The GSTN manual "Create and Submit GSTR-3B"
  (tutorial.gst.gov.in/userguide/returns/Create_and_Submit_GSTR3B.htm, read 2026-11-28) describes
  PDF downloads only, the GSTR-3B offline utility is a download behind the GST portal's firewall
  to automated clients, and developer.gst.gov.in's returns page lists no GSTR-3B API detail
  (2026-11-28). Only third-party API pages carry the keys, and those are not a source. The export
  is the tab-separated text of `ledgerly export gstr3b`.
- **FIXED (round s66)** table 6.1 (payment of tax) for a period with reverse-charge purchases: the
  3.1(d) tax is its own row, paid in cash only (s.49(4) with s.2(82)), each head rounded (s.170),
  and the 4(A)(3) credit joins the accepted credit in the set-off. Reverse-charge records are not
  part of IMS (GSTN "FAQs on IMS Dashboard" FAQ 8 and 17,
  tutorial.gst.gov.in/userguide/returns/FAQ_IMS_Dashboard.htm, read 2026-12-09), so a 2B record
  marked `rev` "Y" counts as neither accepted nor no-action credit, and an accepted one whose file
  does not say refuses the payment (with no action it is shown apart, as it is never used). Each
  row's cash is rounded to the rupee on its own (s.170): the GSTN manual "Create and Submit
  GSTR-3B" (tutorial.gst.gov.in/userguide/returns/Create_and_Submit_GSTR3B.htm, read 2026-12-09)
  keeps "Net Tax Payable - Reverse charge" apart from "Other than reverse charge" and says reverse
  charge liabilities "can be paid off only through balance available in the cash ledger". A period whose 3.1(d) or 4(A)(3) cannot be worked out is refused with
  that table's reason. Home's GST cash payable includes the row. Tests:
  `ledgerly-sample/tests/s66_payment_reverse_charge.rs`, `ledgerly-app/tests/s16_gst_3b.rs`; mock
  `gst.gstr3b` (the row, nil in November).
- **FIXED** (round s66) a 2B record marked reverse charge, which IMS does not hold (FAQ 8 and 17
  above), is still compared with the books but takes no IMS action: the 2B and IMS tab shows
  "Reverse charge: not part of IMS" in place of the action and offers no Accept, Reject or
  Pending; the engine refuses an action on it (`ApiError::ImsReverseChargeRecord`); it is not
  open and not counted as no action on the tab or Home (`Gstr2bRow::awaits_ims_action`). TallyPrime's
  IMS help pages (read 2026-12-09) say nothing of reverse-charge records. Mock and app
  `gst.recon-reverse-charge`.
- **BUILT** (rounds s68, s71 and s89) the self-invoice (s.31(3)(f), Rule 46) and the payment
  voucher (s.31(3)(g), Rule 52) of a reverse-charge purchase: issued, numbered, printed, shown
  again and withdrawn from the saved purchase (Alt+I and Alt+Y, mock `balance-sheet.voucher-rcm`,
  `-rcm-part`, `-rcm-payment`, `-rcm-withdraw`) and with `ledgerly rcm`; part payments and one
  payment against several purchases included. A number is refused when already issued for that kind
  of document, GSTIN and financial year; a withdrawn one stays in the list and counts as cancelled
  in GSTR-1 Table 13 (round s90, the entry below). Sources: Rules 46, 47A and 52, CGST Act s.13(3)
  and s.31(3) (cbic-gst.gov.in, read 2026-12-20; `ledgerly_gst::rcm_documents`).
- **DELIBERATE** the tax of a part payment is the rate of the amount paid up to it, rounded once to
  the paisa, minus the same for the payments before it: no source gives a rounding rule for parts,
  so the payments are made to add up to the purchase's tax exactly.
- **NOT BUILT** for these documents, each refused with its reason: a payment voucher for an advance
  paid before the invoice (the rate and the purchase are not known), for a payment on account, and
  for a part payment of a purchase at several rates (no source says which line it settles); the
  Rule 47A last day of a receipt before 1 November 2024 (no limit was read); a company with several
  GSTINs in force on the purchase's date (a voucher records its GSTIN since round s110, but these
  documents do not use it yet). The app captures are not taken.
- **BUILT, PARTLY** (round s90) GSTR-1 Table 13, documents issued: the
  recipient's invoices (row 2) and the payment vouchers (row 7) of reverse-charge purchases are now
  listed, from the numbers the company file holds (round s71 and s89), per GSTIN. The engine reads
  no settings: `build_gstr1_with_documents` takes the documents as input (`IssuedDocument`: kind,
  number, date of issue, withdrawn) and `Api::gstr1` passes them in, so the section count, the JSON
  and every export read the same `doc_issue` list; tables other than 13 do not change, and with no
  such document Table 13 is as before. A withdrawn number counts in the total and in cancelled (net
  issued is the portal's total minus cancelled); a document belongs to the return of the month of
  its date of issue (a payment voucher: its payment's date). Sources read 2026-12-20: the form's
  Table 13 rows 1 to 12 and columns, in the CGST Rules Part B GSTR-1 form (through the copy at
  img-www.gstzen.in/articles/gst/forms/returns/gstr-1/form-gstr-1.pdf; the CBIC PDF would not open:
  certificate error); the GST Council flyer chapter 33 (gstcouncil.gov.in, "invoices, Debit note,
  Credit Note, Receipt Voucher, Payment Voucher, Refund Voucher and Deliver Challan issued and/or
  cancelled during the Tax period"); GSTN advisory, tutorial.gst.gov.in
  `downloads/news/updated_advisory_hsn_table12_25042025.pdf` (Table 13 mandatory from the May 2025
  return period; an error if B2B or B2C supplies are reported and Table 13 is not filled); the
  GSTR-1 user guide, tutorial.gst.gov.in (the summary tile shows "Total Docs, Cancelled Docs and
  Net Issued Docs"; Note 6 "Table 13 of GSTR-1 is mandatory"); the accounting product's help,
  help.tallysolutions.com/tally/india-gst-data-capturing-in-gstr-1-e-return-tally/ (document
  summary: nature of document, serial numbers from and to, total number, and cancelled "during the
  return period"; it does not say which voucher types feed which nature, nor whether a cancelled
  voucher is also in the total). **Not settled by any page read:** whether a cancelled document is
  in the total (taken from the form's three columns: total, cancelled, net issued), and which date
  puts a withdrawn document in a period (its date of issue is used, as for an invoice). **NOT
  BUILT, NAMED instead** (the Table 13 section's note, `Gstr1Return::table13_notes`): debit notes
  that are not stated to be raised on a customer (row 4; "add it on the portal under Debit Note";
  one that is so stated is counted, round s105), and delivery notes that record no purpose (rows 9
  to 12; "add it on the portal under the right delivery challan row"; one that records a purpose is
  counted, round s94). Revised invoices (3), receipt vouchers (6) and refund vouchers (8) are not
  summarised, as before. The screen shows the note on the section row (`Gstr1Section::note`); no
  mock state shows it. Tests: `ledgerly-api/tests/s90_gstr1_rcm_documents.rs` and
  `s90_gstr1_note_documents.rs` (not run locally).
- **DELIBERATE** a reverse-charge purchase needs its supply date (the s.13(3) time of supply: the
  payment, the 61st day after the invoice, or the recipient's invoice date from the Finance (No. 2)
  Act, 2024); without it 3.1(d) and 4(A)(3) are `Unsupported` when the voucher is dated in the
  period or the 61 days before it. The commencement date of s.13(3)(c) was not read, so the engine
  does not work the date out itself.
- **FIXED (round s44)** when the pack has no `rcm.classes` entry on a purchase's date but lists
  the classes on other dates (before 18 July 2022 in the shipped pack), an unmarked purchase that
  posts no GST on a taxable line makes GSTR-3B `Unsupported`, naming the voucher, instead of a
  4(A)(5) credit computed from its rates (`rcm.rs` `unmarked_class_match`; test
  `s23_gstr3b_rcm.rs::an_unmarked_purchase_without_tax_before_the_class_list_is_unsupported`, seen
  failing: `s44-seen-failing/rcm-before-index.log`). With the shipped packs the rates before
  22 September 2025 are pending, so such a purchase was already `Unsupported` on its rate; the
  guard holds for a pack with verified earlier rates. A pack with no class list at all is
  unchanged (the forward path decides).
- **DELIBERATE** a recipient that is an LLP for a class naming a body corporate (sl.15), or a trust,
  society or HUF for a class naming a body corporate or firm: whether either is a "body corporate"
  under Companies Act s.2(11) is not settled from the sources read, so it is Unsupported.
  Round s32 audit: whether either is a body corporate is not settled in the sources, and a guess
  would tax the wrong party.
- **DELIBERATE** the 180-day rule (s.16(2) second proviso, Rule 37(1)) as its own working and
  screen, not as GSTR-3B rows: `Api::unpaid_bills` (`ledgerly_gst::unpaid_bills`) lists every
  forward-charge purchase with claimable credit that is not paid in full on the day, with the bill,
  the unpaid balance, the credit, the 180th day and the tax period whose GSTR-3B carries the
  reversal; after the 180 days, the Rule 37 reversal itself. The screen opens from the GSTR-3B tab
  with Alt+U (mock `gst.unpaid-bills`, `gst.unpaid-bills-no-filing`). The tax period depends on the
  filing frequency, so with none recorded the return is "Not named" and the screen asks Monthly
  (M) or Quarterly (Q); it is never taken as monthly. A bill the books cannot place (no tax line, no
  supplier, a payment that cannot be tied to it, a purchase from a party outside India) is a row
  with the engine's reason. Each bill's
  s.16(4) limit is 30 November after its financial year, or the day the annual return was
  furnished when that is recorded and earlier (round s110); with none recorded it is still shown
  with "or the annual return if furnished earlier". Sources: CGST
  Act s.16 and CGST Rules Rule 37 on the CBIC tax information portal, read 2026-11-27.
- **FIXED (round s30, line corrected round s44)** an app capture of the mock's
  `gst.unpaid-bills-due`: the shot in `examples/s30/mod.rs` pushes the unpaid bills screen on
  15 Jun 2027 over the monthly-filing sample, and its capture has been in
  `design/app-captures/*/gst.unpaid-bills-due.webp` since 29fb30ae; this line was left as FIX.
  Recaptured round s44: the rows match the mock's. Its breadcrumb is "Home > Unpaid bills",
  without the mock's "GST returns" step, as the screen is put on the stack directly.
- **FIXED (round s110)** the day an annual return was furnished is recorded
  per GSTIN and year (`ledgerly gst-facts annual-return`) and ends the s.16(4) limit on input
  credit and the s.34(2) limit on a credit note when it is earlier than 30 November. **FIX** no app
  screen records that day, the answer on s.9(5) operators or a cancelled registration: they are set
  through the API and the command line. **FIX** Rule 43
  (capital goods) is worked out in `ledgerly_gst::itc_conditions` but no report,
  screen or journal reason uses it; Rule 42 has them (round s95, below).
- **BUILT, PARTLY REFUSED** (round s111) the 180-day rule where the payment does not name the bill,
  and with debit notes (`ledgerly_gst::rule37_settled`). A purchase is paid when nothing at all was
  left to pay the supplier at the end of a day from the purchase to the 180th; no order of
  appropriation is assumed. A debit note whose GST GSTR-3B takes off the credit and whose amount is
  set against the bill lowers the bill's value and credit (CGST Act s.34(1), read 2026-12-25).
  **REFUSED**, naming the bill: a balance left on a ledger not kept by bill or with a payment on
  account; a bill settled by a journal (a set-off, or TDS deducted by journal: no page read says it
  is payment); a commercial note with no GST; a debit note dated after the 180 days of a bill then
  unpaid.
- **NOT BUILT** a journal that reclaims a Rule 37 reversal: the amount is an information line. It
  needs a reason of its own, limited to that line less what was reclaimed before.
- **BUILT** Rule 37A as the reversal and reclaim journals with the reason "supplier has not paid the
  tax" (Notification 26/2022-CT para 6, read 2026-12-25). What the supplier filed is not in the
  books, so no list or reminder of the 30 September and 30 November dates is made.
- **FIXED (round s32)** the count of the 180 days: "from the date of issue" was read either way,
  and a payment on the disputed day, or 180 days whose two possible ends fell in different tax
  periods, was `Unsupported`. The General Clauses Act 1897 s.9(1) (indiacode.gov.in, read
  2026-12-06; saved as claude-tmp/s32-sources/general-clauses-act-1897-s9.txt) says "from"
  excludes the first day, and s.16(2)'s second proviso is a Central Act's text: the 180th day is
  the invoice date plus 180, a payment on it is in time, and the reversal is in the tax period
  after that day (`ledgerly-gst/tests/s23_itc_conditions.rs`). The SGST head uses the same count:
  the State GST Acts repeat the proviso, and each State's General Clauses Act was not read.
- **DELIBERATE** rounding of a proportionate reversal (Rules 37 and 42): neither rule says how it is
  rounded, so a share that is not a whole number of paise is `Unsupported`.
  Round s32 audit: neither rule gives a rounding, and any rounding chosen here could differ from the
  officer's by a paisa.
- **DELIBERATE (round s45, was FIX)** Rule 37 for invoices whose 180 days end before 1 October 2022
  (invoices up to 3 April 2022): the earlier text
  (GST Council's consolidated CGST Rules as amended up to 1.6.2021,
  gstcouncil.gov.in/sites/default/files/2024-04/01062021-cgst-rules-2017-part-a-rules.pdf, read
  2026-12-07) has the details furnished "in FORM GSTR-2 for the month immediately following the
  period of one hundred and eighty days", and r.37(2) adds the credit to the output tax liability
  "for the month in which the details are furnished". The books hold no GSTR-2 filing, so the month
  (and the table) would be a guess: `Unsupported`, naming GSTR-2 (test
  `before_1_october_2022_rule_37_waits_on_form_gstr_2_so_it_stays_unsupported`).
- **FIX** Rule 37 for invoices of 4 April to 30 September 2022, whose 180 days end after the
  substitution of 1.10.2022: neither text read says which governs (26/2022-CT's amendment of
  Rule 37(1), read 2026-12-07, has no transition words; 19/2022-CT, the substitution, was not read). `Unsupported` saying so (test
  `an_invoice_whose_180_days_straddle_1_october_2022_says_which_text_governs_is_not_settled`); a
  CBIC circular or the transition text would settle it.
- **FIXED (round s72, no capture yet)** re-availing under Rule 37(2) after a later payment: the unpaid
  bills working and screen list it (mock `gst.unpaid-bills-reavailed`), as what the rule gives; the
  books do not record whether the reversal was filed. Round s68 built the engine (`ledgerly_gst::itc_conditions::rule37_reavail`; Rule 37 read 2026-12-18 on
  taxinformation.cbic.gov.in): credit x payment / value, in each head, never more than was
  reversed, with the earliest return that can carry it.
- **BUILT (round s110, no capture)** s.16(6), the later limit after a
  revoked cancellation of registration: thirty days after the revocation order, only for a return
  of the period from the cancellation to the revocation, and only when the credit was in time on
  the date of the cancellation order (CBIC Circular 237/31/2024-GST para 1.2, read 2026-12-21). The
  dates are recorded per GSTIN (`ledgerly cancellation record`). A return only partly within those
  days is refused where it matters. **FIX** a document dated before 1 April 2021 whose cancellation
  was ordered after the 30 September following its year is `Unsupported`: the due date of that
  September return is not held.
- **FIXED (round s59)** in the engine, the Rule 42(1)(i) second proviso: with no turnover in the
  period, E/F is taken from "the last tax period for which the details of such turnover are
  available, previous to the month" (CGST Rules 2017 r.42, taxinformation.cbic.gov.in, read
  2026-12-08), given as that period's E and F (`CommonCreditInputs::last_period_turnover`); without
  it, or with a period that has no turnover, it stays `Unsupported`. The Rule 42 report (round s95,
  below) uses it. Test (seen failing, `s59-seen-failing/gst-rule42-proviso.txt`):
  `s23_itc_conditions.rs::rule_42_with_no_turnover_takes_e_and_f_of_the_last_period_with_turnover`.
- **BUILT (round s96)** a debit note with items takes the returned
  quantity out of stock (outward at the note's own amount); a debit note line with no quantity moves
  no goods; a cancelled voucher kept with items has no movement; a post-dated item voucher moves stock
  from its date. Pages read 2026-12-20: help.tallysolutions.com/tally/purchase-returns-tally/ and
  /tally-prime/purchase-process/purchase-returns-tally/ (data entry only, nothing on stock),
  /stock-items-faq/ and /tally-prime/inventory/stock-valuation-faq/ (a debit note with a blank
  quantity is adjusted against the first purchase; no word on a note with quantity),
  /costing-methods/ and /costing-method (silent on returns), /tally/day-book-tally/ (a cancelled
  voucher is kept, number intact; silent on stock), /accounting-and-inventory/accounting-entry-tally/
  (a post-dated voucher does not affect the regular books until its date; silent on stock),
  /physical-stock/ (silent on the value of an excess), /tally-prime/sales-process/sales-return-tally/
  (a sales return increases stock by the returned quantity; silent on its value).
- **BUILT, PARTLY REFUSED** (round s96) the closing value of an item with a debit note with items:
  `ledgerly_stock::returns` works it out two ways (A: the return is an issue at the method's cost;
  B: the quantity and the note's amount come off the purchase it came from, every earlier purchase
  that could have held it, and the opening stock, being tried; average cost has one pool, so one
  reading; every reading, exactly, since round s111; a place that holds the quantity but not the
  amount refuses the item only while its cost can be in the closing value; nothing left in stock,
  and standard cost, need no reading) and shows the value only when all agree to the paisa; else
  the item is refused naming the note and the difference. A debit note line with no quantity comes
  off the first purchase under average cost (Stock Items FAQ, read 2026-12-20: "the value will get
  adjusted with first purchase", "Calculation is based on the inward value"); standard cost is
  unchanged; FIFO and last purchase cost try every layer and none, and show the value when all
  agree (round s111), since no page says which layer changes. The balance sheet and profit and loss
  need every item and name the item and the note.
- **BUILT (round s96)** the stock summary refuses only the items it cannot value:
  `stock_summary_by_item` takes the items with no value and why (a stock journal, a tracking
  number, a negative or missing standard cost, a return that cannot be valued), keeps their
  quantities, puts the reason in their value, rate and consumption cells, and makes every total
  that includes them `Unsupported` naming the item; a filter by item that leaves them out gives a
  total without them. The godown and batch summaries do the same since round s111. Mock state
  `stock-summary.item-refused`; the screen, the export and the command line show the engine's cells
  as they come. Hindi words for the new state are not added.
- **BUILT (round s96)** the stock summary screen shows a refused item as the mock does: "Not shown"
  in its cost and value cells (recognised by the engine's marker, `ledgerly_api::STOCK_UNSHOWN`,
  the start of the `what` of every refused cell, never by the words of the reason), "Not shown: no
  value for <items>" after the total's label (the first item and a count when the names are long),
  and an amber note over the table with one sentence per item, the engine's reason; when some items
  are provisional and others refused, both notes show. The screen reader's name for the line, the
  CSV, the XLSX and the printed report keep the engine's full words (the print wraps a cell over
  lines). The balance sheet and profit and loss show a whole-report refusal as the wrapped red note
  with the item and the entry, and the command line prints it whole. The words are in the English
  and Hindi catalogues.
- **BUILT (round s111)** FIFO and last purchase cost with several returns: the least and greatest
  value over all readings are worked out exactly (`ledgerly_stock::returns`), checked against a
  brute-force listing. Refused: readings that differ (the reason gives the item, the notes and both
  figures); a return larger than any one purchase at mixed prices; more than 500,000 steps for an
  item (many different returns at once).
- **BUILT, NOT VERIFIED** (round s110; was: valued as an inward at the note's
  amount) goods a customer returns come back at cost, as a negative outward, under every costing
  method. No page read states the value in words (the sources are in `ledgerly_stock::avg`).
  A physical count above the book quantity,
  or on the date of another movement, stays refused: the Physical Stock page is silent on both.
- **BUILT (round s95)** the Rule 42 report and entry:
  `ledgerly_gst::rule42_report` (month and year), the screen (Alt+R on GSTR-3B, Y for the year, E to
  type the credit used for one purpose), `export rule42` on the command line, and three Journal
  reasons (`rule42_monthly`, `rule42_excess` into 4(B)(1); `rule42_reclaim` into 4(A)(5) and
  4(D)(1)). The books hold no mark for what a purchase is used for, so T1, T2, T4 and capital goods
  credit are typed per period and kept; unmarked credit counts as common and the report says so.
  What is reversed is T1 + T2 + D1 + D2 (rule 42(1) lets only C1 = T - (T1 + T2 + T3) be
  credited and T3 is already in 4(B)(1)); in the year the journals are set first against the
  year's T1 + T2, and only what is above that is compared with the final D1 + D2; a shortfall of
  T1 + T2 is its own row. A year that has not ended shows its figures as so far and no advice;
  tax periods before the registration takes effect or the books begin are left out and named;
  marks kept that cannot be read make the working `Unsupported`. Ctrl+E saves the text, as the
  CMP-08 screen does, and `export rule42` writes the same text.
  Sources: CBIC Circular 170/02/2022-GST para 4.3 B (read 2026-12-20, gstcouncil.gov.in); the
  accounting program's GSTR-3B help (help.tallysolutions.com/gstr-3b-report/, read 2026-12-20) for
  the journal natures; rule 42 text read on taxinformation.cbic.gov.in on 2026-12-18 (round s68)
  and on the commentary page gst.taxbykk.com on 2026-12-20, as the official page would not open
  that day. Still open: interest under rule 42(2)(a) has no rate in the
  rule pack, so only the start date is shown; capital goods (rule 43), land, buildings, securities
  and para 5(b) construction supplies are not told apart; non-GST outward supplies count in E and F
  (s.2(47) and s.2(112)) less the excise duty and sales tax in their value, which the books do not
  hold, so the working is `Unsupported`; a period with no shared credit needs no turnover (round
  s110); the return due date is not read, the last day is the end of
  September.
- **FIXED (round s95, was: no report or screen shows Rule 42(2)'s annual recomputation)**, the
  note below stays as history: the books hold no T1-T4 split for the year. Round s68 built the engine
  (`ledgerly_gst::itc_conditions::rule42_annual_recomputation`; read 2026-12-18 on
  taxinformation.cbic.gov.in) for 2019-20 on, each head on its own. Interest is `Unsupported`: the
  rule gives no day count or rounding.
- **ENGINE ONLY** (round s110) the real-estate formulas of Rules 42(3)-(6) and
  43(2)-(5) (`ledgerly_gst::real_estate_credit`; read 2026-12-21 in CBIC's rules as amended to 1
  January 2022 and Notification 16/2019-CT). **NOT BUILT** a screen, a report or an API for them,
  and the monthly carpet-area E/F of the first provisos to rules 42(1)(i) and 43(1)(g).
  `Unsupported`: a share that is not whole paise, the amount of interest, and the last return when
  completion and first occupation fall in different years.
- **NOT BUILT** Rule 43(1)(g) Te: the formula uses 'Tr', whose defining clause (f) was omitted from
  1 April 2020 (Notification 16/2020-CT); the text read defines it nowhere else, so Te is `Unsupported`.

## Masters (`masters.*`)

- **DELIBERATE** composition company and CMP-08 screen (round s23): Setup's company step has
  "Registration type" (Regular or Composition, "Set Up GST Details in Company",
  help.tallysolutions.com/set-up-gst-details-in-company/, read 2026-11-28) and, for Composition,
  the CMP-02 category in place of the GST filing frequency; a composition company needs a GSTIN
  (CGST Act s.10(1)). Such a company's GST returns open on CMP-08 alone (no GSTR-1 or GSTR-3B
  tab) for the last quarter that ended, with the four quarters before today in the Alt+F2 list;
  with no category stored the screen asks for it and shows no figure. The working
  (`ledgerly_gst::composition::build_cmp08`): row 1 bills of supply net of credit notes; central
  tax Rule 7 and State tax rule 7 of the Maharashtra GST Rules, each rounded off to the nearest
  rupee (CGST Act s.170, taxinformation.cbic.gov.in, read 2026-11-28); cess nil (GST
  (Compensation to States) Act s.8(1) proviso, "no such cess shall be leviable on supplies made
  by a taxable person who has decided to opt for composition levy", taxinformation.cbic.gov.in,
  read 2026-11-28); row 2 nil when no purchase is under reverse charge; row 3 their sum. The
  category is the CMP-02 Table 5 declaration (Notification 05/2026-CT para 25), stored as the
  setting `gst.composition_category`. The option cards show their key under the text, where the
  mock puts it after the title (the shared option card has no title key). The assistant's
  GSTR-3B link (`screens/ask.rs`) still opens the regular GST screen; release 1.0.0 has no AI.
- **PARTLY BUILT (round s87)** composition State tax outside Maharashtra. Read on 2026-12-20, from
  text on public pages: Gujarat GST Rules "Amended as on the 1st January, 2022"
  (www.gstcouncil.gov.in/sites/default/files/2024-02/the_gujarat_goods_and_services_tax_rules_2017_amended_up_to_01-01-2022.pdf):
  rule 7 Table substituted by notification GHN-58 dated 29 June 2020 (No. 50/2020); the copy gives no
  effective date, so quarters from 1 July 2020 are worked out and earlier ones are `Unsupported`.
  Telangana, "Updated TGST Rules, 2017" (www.tgct.gov.in/tgportal/Docs/Notifications/TGST/Updated%20TGST%20Rules,%202017.pdf):
  Table substituted by G.O.Ms No. 113 dated 21.10.2020, "w.e.f. 01.04.2020". Andaman and Nicobar
  Islands, a Union territory without a legislature: UTGST Act s.21 (the Act as passed, copy at
  www.gstcouncil.gov.in/sites/default/files/2024-03/anneure_6_utgst-act_2017.pdf) applies the CGST
  Act's composition provisions to Union territory tax, and Notification 5/2017-Union Territory Tax
  para 2 (30 June 2017) applies the CGST Rules on composition levy to the territory mutatis mutandis;
  so rule 7 of the CGST Rules is its Table, from 1 April 2020. The copy of that notification read
  (www.gstgyaan.com/pdf/05-2017-union-territory-tax-dt-30-06-2017.pdf) is on a private site; the
  CBIC page (cbic-gst.gov.in/hindi/union-territory-tax.html) lists the notification, but its PDF
  link did not open. Sl.1 to 3 are the same in all four; sl.4 (s.10(2A)) is three per cent of the
  turnover of supplies in Gujarat, Telangana and the territory, and of taxable supplies in
  Maharashtra. **States and territories read:** Maharashtra, Gujarat, Telangana, Andaman and
  Nicobar Islands. **Not read (State tax `Unsupported`, named in the message):** every other State
  and Union territory. Tried and failed: Karnataka (the gstcouncil.gov.in copy is the 2017 text as
  first made, with one per cent for manufacturers), Kerala (the gstcouncil.gov.in file is the old
  Sales Tax Rules), Arunachal Pradesh, Mizoram, Uttarakhand (2017 text as first made), Odisha
  (scanned 2017 gazette), Bihar and Uttar Pradesh (certificate errors), Rajasthan, Haryana, Punjab,
  Tamil Nadu, Delhi (no consolidated text reached); Chandigarh, Lakshadweep, Dadra and Nagar Haveli
  and Daman and Diu, Ladakh: their UT rules were not opened. Never one State's rate from another's.
  Round s55 (2026-12-08): gst.kar.nic.in, commercialtax.gujarat.gov.in and dvat.gov.in did not load;
  ctd.tn.gov.in has an expired certificate; keralataxes.gov.in lists the Kerala rules as first made
  with 2017 and 2018 amendments only.
- **DELIBERATE** the special-category States' lower turnover limit (s.10(1) proviso): the program
  uses no turnover limit for the composition option (the company's registration says whether it is
  composition), so nothing is built or read for it.
- **DELIBERATE** Maharashtra rule 7 sl.4 (s.10(2A)) is three per cent of "the turnover of taxable
  supplies of goods and services in the State", as the consolidated copy reads; the CGST Rule's
  sl.4 is "turnover of supplies" after Corrigendum G.S.R. 412(E) (25.06.2020). No Maharashtra
  corrigendum was found, so the two halves of a s.10(2A) person's levy use different bases.
- **DELIBERATE** s.170 rounding is applied to each row's central and State tax on the statement
  ("Amount in ₹ in all tables", 05/2026-CT para 27), half a rupee up and less ignored; row 2 is
  nil whenever it is a value, so row 3 is the sum of rounded rows and the order never matters.
  The engine's exact `cmp08_central_tax` still refuses a fraction of a paisa.
- **DELIBERATE** the CMP-08 table 3 of Notification 05/2026-Central Tax para 27 (26 Oct 2026, in
  force 1 Nov 2026; taxinformation.cbic.gov.in/content/pdf/tax_repository/gst/notifications/central-tax-05-gst-27102026.pdf,
  read 2026-11-28; its corrigenda of 18 and 25 Nov 2026 touch no CMP-08 line) applies from the
  quarter October to December 2026, the first whose statement is due after 1 November 2026: row 1
  goods, 1(a) services other than through an ECO liable under s.9(5), 1(b) services through such
  an ECO (no tax, instruction 3C). A service is a line coded with a SAC. Because the books do not
  record whether a sale went through an electronic commerce operator, any service line in such a
  quarter makes rows 1, 1(a), 1(b) and 3 `Unsupported`, and a line with no HSN or SAC code makes
  row 1 `Unsupported`. A restaurant (Schedule II 6(b)) or s.10(2A) service provider therefore gets
  no CMP-08 working from October 2026.
- **DELIBERATE (round s87)** CMP-08 rows 4 (interest) and 5 (tax and interest paid): the books hold
  no tax payment marked for CMP-08 and no interest working, so the screen and the text export say
  these rows are entered by hand on the portal and show no figure (not a zero). The portal's CMP-08
  help (tutorial.gst.gov.in/userguide/returns/FAQs_CMP02.htm and errors_cmp08.htm, read
  2026-12-20) says nothing on how interest or payments are filled, and that there is no late fee for
  CMP-08; no cited rate and day count for composition interest was read, so interest is not worked
  out. Extended due dates are not modelled. Voucher tax refuses a composition company's sale (a bill
  of supply has no shape in the tax breakup or the print), and a composition company's purchase
  credit is `Ineligible` (s.10(4); G7, closed 2026-11-28).
- **NOT BUILT** GSTR-4: the GST portal's GSTR-4 manual
  (tutorial.gst.gov.in/userguide/returns/manual_GSTR4annual.htm, read 2026-11-28) gives the annual
  return's tables (4A registered non-RC, 4B registered RC, 4C unregistered, 4D import of services,
  5 CMP-08 summary, 6 rate-wise RC inward and outward, 7 TDS/TCS); 05/2026-CT para 50 substitutes
  table 5 with the CMP-08 rows above. The form text was read on 2026-11-29: FORM GSTR-4 as
  substituted by Notification 31/2019-Central Tax para 23, with 12/2024-CT para 33 (due 30 June
  from FY 2024-25) and 05/2026-CT para 50 (table 5). Tables 4 and 6 need rate-wise values of a
  composition company's purchases and sales, which voucher tax refuses; table 6's tax columns are
  `<Auto>`, worked out by the portal with no rounding rule stated, so a figure from the books could
  differ from the portal's by the s.170 rounding of each CMP-08. Table 5 is `<Auto>` from the
  CMP-08 statements "declared earlier" (instruction 5), and table 8 from the CMP-08 payments: a
  filing record the books do not keep. Table 7 is TDS/TCS credit, auto-populated.
- **FIXED (round s74, no capture yet)** a sale to a UIN holder: the party holds a UIN
  (`ledgerly_core::Uin`), the sale is in GSTR-1 table 4A and the 12 B2B tab and in GSTR-3B 3.2, and
  the invoice prints it. The UIN's layout is checked, not its check character (no source read
  states how it is worked out; the GSTIN method gives the right one for the two published numbers
  tried). The UIN goes in the JSON's `ctin`: the form has one "GSTIN/UIN" column, and GSTN's JSON
  schema was not read.
- **BUILT** (round s111) credit and debit notes to a UIN holder in Table 9B, registered, under the
  UIN (GSTR-1 manual, sections 6.3 and 6.8: "Receiver GSTIN/UIN", read 2026-12-25). **NOT BUILT**
  whether an e-invoice or e-way bill is made for one.
- **BUILT** (round s82) a credit note on a supply to an SEZ or on an export. Found through the
  note's reference, it takes the nature of the invoice it corrects (with payment or under LUT), not
  the party's: a note on an SEZ supply is a CDNR note of invoice type SEZ with or without payment,
  a note on an export is a CDNUR note of type "exports with payment" or "exports without payment",
  with its own taxable value and IGST, and Table 12 nets it like any credit note. GSTR-3B table
  3.1(b) is reduced by the same notes (the portal's help fills 3.1(b) from tables 6A, 6B and the
  notes on their invoices; tutorial.gst.gov.in GSTR-3B help, FAQ 6, and the GSTR-1 help, Table 9B
  sections 6.4, 7.4 and 7.9, read 2026-12-20). A note with no reference, a reference that names no
  sale of the party, or a nature that differs from its invoice's stays refused with a reason that
  says what to enter; a 3.1(b) figure that notes take below zero is refused before September 2024
  and shown with its minus sign from then (round s111, the entry on notes below zero). The JSON codes `SEWP`, `SEWOP`, `EXPWP` and
  `EXPWOP` are not checked against an official sample (the offline tool's download was not taken).
  Deemed-export notes were already CDNR notes of type `DE`; they reduce GSTR-3B 3.1(a) since round
  s83.
- **BUILT** (round s83) ordinary credit notes in GSTR-3B. A credit note on a taxable or deemed-export
  supply takes its taxable value and its tax in each head off table 3.1(a), and, for an inter-State
  note to an unregistered or composition recipient, its value and IGST off the table 3.2
  row of that recipient kind and place (the portal's help fills 3.1(a) from GSTR-1 tables 4A to 11
  and the notes of table 9, and 3.2 from 5A, 7B_1 and the same notes; tutorial.gst.gov.in GSTR-3B
  help, FAQ 6, read 2026-12-20). A note counts only where the GSTR-1 builder places it, so the two
  returns agree; otherwise the working is refused, naming the note and GSTR-1's reason. GSTR-1's
  taxable-value comparison with 3.1(a) is now net of the notes. GSTR-9 and the set-off no longer
  refuse a month because of such a note. A 3.2 figure that notes take below zero stays
  refused, and a 3.1(a) figure before September 2024 (round s111, the entry on notes below zero).
- **BUILT** (round s84) the CGST Act s.34(2) time limit for a credit note to reduce tax. Text read
  2026-12-20: the CBIC copy of the Act (cbic-gst.gov.in/pdf/CGST-Act-Updated-31082021.pdf, p.63)
  has the details declared "in the return for the month during which such credit note has been
  issued but not later than September following the end of the financial year in which such supply
  was made, or the date of furnishing of the relevant annual return, whichever is earlier";
  Finance Act 2022 s.102 (gstcouncil.gov.in/sites/default/files/2024-04/finance_act_of_2022.pdf)
  substitutes "the thirtieth day of November" for "September", from 1 October 2022 (Notification
  18/2022-CT; the notification itself was read only in secondary summaries). Finance Act 2025
  s.126 replaced the proviso (output tax is reduced only if the registered recipient has reversed
  the credit, or the incidence of tax was not passed on), from 1 October 2025 (Notification
  16/2025-CT, taxguru page; the Gazette was not read): that is a fact of the recipient's books and
  is not checked. Finance Act 2026 s.154 only adds discounts to s.34(1); sub-section (2) is
  untouched (Gazette extract, cloudfront.net copy). Built: a note on an invoice of an earlier
  financial year counts when dated by 30 November after that year, else the month refuses by name;
  within a year there is no limit. Since round s110 the note counts when the return of its month
  is furnished by 30 November, not when it is only dated by then (Ministry of Finance release of 4
  October 2022, gstcouncil.gov.in/sites/default/files/2024-02/pib1865179.pdf, read 2026-12-21): the
  day the GSTR-3B is marked filed decides, else its due date, else the month refuses by name, so a
  November note is too late. A recorded annual return ends the limit earlier. NOT BUILT: a note
  dated before 1 October 2022 across a year end (the old "September" text);
  a note that names no invoice and no date is refused (enter the reference or its date).
- **BUILT** (round s84) debit notes to suppliers (purchase returns and price cuts) in GSTR-3B. Source
  (tutorial.gst.gov.in GSTR-3B help, read 2026-12-20): 4A(5) is auto-populated "on net basis" from
  GSTR-2B and "covers Invoices, Debit notes and Credit notes on net basis". CBIC Circular
  170/02/2022-GST para 4.3 C (read 2026-12-20) puts only Rule 37, s.16(2)(b) and (c) and mistakes
  in 4(B)(2), so a return is not there. The note's tax comes off 4(A)(5) of the month the note is
  dated in; eligibility comes from the purchase corrected (supplier's invoice number as the
  note's reference, line by line on the same ledger). Blocked or marked credit leaves 4(A)(5)
  and 4(B)(1). NOT BUILT, refused by name: reverse-charge notes and purchases, composition or
  unregistered suppliers, exempt, nil-rated or non-GST lines (table 5), a purchase not found or
  dated after the note, a head of 4(A)(5) that falls below zero (the help lets it be negative;
  how 4(C) and the set-off carry it was not read). The month the supplier reports the note in
  GSTR-2B is not known; the note's date is used. The Finance Act 2025 s.34(2) proviso (the
  recipient reverses the credit attributable to the note) is met by the net 4(A)(5).
- **BUILT** (round s84) dependents: the set-off uses the net claimable credit; the Rule 37
  working refuses a purchase that a debit note names (the rule's text read does not say whether a
  return counts as paid); the payment working refuses accepted 2B notes by name as before, and
  an accepted credit above the net claimable credit is refused. GSTR-9 here has Part II tables 4
  and 5 and table 17 only, so tables 6 and 7 (credit) are not built; Rules 42 and 43 take their
  totals as inputs (nothing reads the working yet), so no total counts a note twice.
- **BUILT, PARTLY REFUSED** (round s111) credit notes with an exempt, nil-rated or non-GST line. The
  texts, read 2026-12-25, are quoted in `ledgerly-gst/src/gstr1/nil_notes.rs`. Settled: GSTR-3B
  3.1(c) and 3.1(e) are net of them (GSTR-3B help FAQ 6, "Negative values may arise in these tables
  due to credit notes"; FORM GSTR-3B instruction 1); GSTR-9 has them in 5H, with 5D to 5F before
  them (instruction to 5H; the option to net them ran to FY 2023-24 and is not taken); Table 14(a)
  is net of them. **NOT SETTLED, REFUSED by name**: their table in GSTR-1. For 9B: Notification
  26/2022-CT, "Credit and debit notes issued during the period shall be reported", with Table 8 not
  said to be net as Table 7 is, and GSTR-9 row 5H. For 8: the heading of Table 9 (Tables 4, 5 and
  6), the portal filling 3.1(c) and 3.1(e) from Table 8 alone, and its 5H from the notes on 5A to 5C
  alone. So the note is listed, Table 8 is before it and the JSON file is refused; its taxable lines
  are in Table 9B or 7. Needs one filed return or a GSTN answer to settle. A Table 7 row below zero
  is given (FORM GSTR-1 instruction 12(ii), Notification 26/2022-CT), and so is a figure of 3.1(a),
  (b), (c) or (e) from September 2024 (portal manual "Create and Submit GSTR-3B"). Still refused,
  each by name: a Table 3.2 row below zero, the JSON file of a month with a figure below zero and
  the payment of tax of one with 3.1(a) or (b) below zero (Negative Liability Statement not in the
  books), a below-zero 4(A)(5), a debit note on a customer with an exempt, nil-rated or non-GST line
  (the same two tables of GSTR-1, and no page read puts it in 3.1(c)), table 5 net of notes, a
  non-GST line beside zero-rated ones.
- **OPEN** (round s111) goods returned without GST (a note outside CGST Act s.34 that takes stock
  back): the journal for a financial credit note moves no stock, and a credit note in as-voucher
  mode is still held back by GSTR-1.
- **FIXED** (round s84) deemed exports: the portal's help puts them (GSTR-1 table 6C) and the notes
  on them in 3.1(a), as `gstr3b.rs` does; `gstr1_sections.rs` wrongly said they "belong to 3.1(b)"
  and refused the GSTR-1 against 3.1(a) comparison. Both now say 3.1(a); SEZ (6B) is 3.1(b).
- **BUILT, PARTLY REFUSED** (round s97) GSTR-1 Tables 11A and 11B and GSTR-3B 3.1(a) take the tax on
  advances received. The receipt screen (Alt+J) keeps goods or services, a rate, "rate not known" or
  "not taxable", and the place of supply with the receipt (mark `gst.advance`); `advance_book.rs`
  works out the tax once, for both returns. Read 2026-12-20:
  help.tallysolutions.com/advances-received/ (the advance amount includes the GST; the invoice is
  set against the advance), tutorial.gst.gov.in GSTR-1 user guide (11A is tax liability from time of
  supply without an invoice in the same period, by place of supply and rate; 11B "Gross Advance
  Adjusted (excluding tax)"), tutorial.gst.gov.in GSTR-3B user guide (3.1(a) fills from tables
  11_I_A1/A2, 11_I_B1/B2 and 11_II; "Negative values, if any, shall not be considered"; from October
  2025 advances do not fill 3.2), gstzen.in Rule 50 text (18% when the rate cannot be determined),
  taxguru.in copy of N.66/2017-CT dated 15 Nov 2017 (no tax on an advance for goods). Choices no
  page settles, so they are stated in the module: each head of each receipt is rounded half up once,
  and a part adjusted against an invoice takes its share by cumulative proportion so the parts add
  up to the receipt's tax; the taxable value of a row is the amount less its tax; an advance and its
  invoice of the same month are in neither table.
- **BUILT** (round s111) an advance refunded by payment in a later period than its receipt: in no
  table (FORM GSTR-1: 11B is adjusted "against the supplies being shown in this tax period"), its
  tax claimed in FORM GST RFD-01 (CBIC Circular 137/07/2020-GST, question 2, read 2026-12-25), named
  on the GSTR-1 screen. A net below zero in 3.1(a), such as an inter-State advance set against an
  intra-State invoice, is given from September 2024 (portal manual "Create and Submit GSTR-3B", FORM
  GSTR-3B instruction 1).
- **REFUSED**, naming the voucher: a refund in the same return period as the receipt (no page says
  whether 11A then holds the advance); an advance with no details, from an SEZ unit, a party outside
  India or a UIN holder, under reverse charge, or post-dated; a credit note or journal set against
  an advance; an invoice dated before the receipt or taking more than it; two receipts of one party
  with one advance name that an invoice is set against; a net below zero in 3.1(a) before September
  2024; Table 3.2 before October 2025 for an inter-State advance; the GSTR-1 JSON export (no page
  read gives the keys for 11A and 11B); the payment of tax of a month with a figure below zero; and
  the annual return for a period that has advances in either table. The refund line is on the screen
  only, not in `ledgerly export gstr1`.
- **FIX** GSTR-1 gaps of blocker 2: a credit note on an SEZ or export supply that cannot be tied to
  its invoice, a credit note to an unregistered recipient that cannot be tied to one B2CL or B2CS
  invoice of its party (no reference, no match, several matches without a reference date, another
  place of supply),
  a screen for the amendments (Tables 9A, 9C, 10 and 11(II) are worked out since round s110, from what was recorded as filed: `ledgerly gstr1-filed record`, `ledgerly export
  gstr1-amendments`; what is refused is listed below),
  e-commerce Table 15 and 14A/15A, and the JSON file of a month that has Table 11A, 11B or 14 (the
  tables are on the screen; no source read gives their keys). Built and no longer open: a debit
  note stated to be raised on a customer (round s105), advances (round s97), Table 14 (round s99)
  and the Table 12 split. Credit notes on B2CL invoices are now CDNUR notes and notes on B2CS
  invoices reduce Table 7, found through the note's reference (`gstr1.rs`). The split is now
  sourced: GSTN's advisory "Reporting of HSN codes in Table 12 of GSTR-1/1A"
  (tutorial.gst.gov.in/downloads/news/updated_advisory_hsn_table12_25042025.pdf, read 2026-11-28;
  also mahagst.gov.in's copy) says that from the May 2025 return period Table 12 has "B2B Supplies"
  and "B2C Supplies" tabs, B2B checked against 4A, 4B, 6B, 6C, 8 (registered), 9A/9B/9C
  (registered), 15/15A (registered) and B2C against 5A, 6A, 7A, 7B, 8 (unregistered), 9A (export,
  B2CL), 9B/9C (unregistered), 10, 15/15A (unregistered). The engine builds the two tabs
  (`gstr1::build_gstr1_hsn_split`), and the GSTR-1 screen shows them as two section rows, "12 HSN
  summary, B2B supplies" and "12 HSN summary, B2C supplies", each held at Needs correction when a
  voucher of its recipients is short of an HSN (mock `gstr1()`; before May 2025 the one row stays).
  The JSON export (screen and `ledgerly export gstr1`) writes the two tabs as the `hsn_b2b` and
  `hsn_b2c` lists of `hsn` from the May 2025 period, the one `data` list before it: GSTN's
  developer-portal release note of 23 January 2025
  (developer.gst.gov.in/pages/apiportal/data/ReleaseNotes/Release_Notes_HSN_Bifurcation_GSTR1_and_1A_G2B_API.pdf,
  read 2026-11-28) says "The save request payload is changed for Table 12 which would now consist
  of hsn_b2b and hsn_b2c list". It names only the lists, so each entry keeps the combined entry's
  attributes, which stay unconfirmed like every other GSTR-1 key (see the writer's module docs).
  The note dates the split from the February 2025 period; the later advisory (updated 25 April
  2025) puts it at May 2025, which the engine follows, so February to April 2025 are written
  combined. The GSTR-1 manual
  (tutorial.gst.gov.in/userguide/returns/Creation_of_Outward_Supplies_Return_in_GSTR-1.htm, read in
  full 2026-11-28) names the tabs without the mapping, and gives Table 14's two tabs (s.52 TCS and
  s.9(5)). The GSTR-1 JSON keys are still not checked against a GSTN offline-tool sample (see
  `ledgerly-gst-formats` gstr1.rs).
- **NOT BUILT, REFUSED by name** (rounds s110, s111) in the GSTR-1 amendments: a document deleted,
  cancelled or moved to another table after filing, an advance row with nothing left, a change in
  Table 8 or 14 (Table 14A), a second amendment of a period's Table 7, and a further amendment of a
  renumbered document. Built in s111: another recipient (FORM GSTR-1 Table 9 has a revised GSTIN; to
  be entered on the portal, as the offline tool keeps the field fixed) and the change in tax in
  GSTR-3B 3.1(a) and 3.1(b) (FORM GSTR-3B instruction 3); Table 3.2 is refused when an inter-State
  change may belong in it. Not built: the amendment tables' keys in the JSON file, a screen for the
  tables, interest under s.50 on tax reported late, and GSTR-9 and Rule 42 do not read the change. A
  change of HSN code alone after filing is not noticed, because the filed copy does not keep Table
  12.
- **DELIBERATE** (round s110) an invoice recorded as filed cannot be moved to another period or
  another GSTIN: the later return would report it a second time.
- **HELD BACK** (round s110) a cash sale whose source voucher gives the buyer's GSTIN: GSTR-1 and
  GSTR-9 wait for it to be put on the buyer's ledger, and so does Table 3.2 of GSTR-3B. A voucher
  whose own GSTIN is not one its ledger has is warned about, and the figures follow the ledger.
  **OPEN** GSTR-3B 3.2 and GSTR-9 do not repeat all of GSTR-1's GSTIN checks.
- **BUILT** (round s111) GSTR-1A from what was recorded as filed (`ledgerly export gstr1a`; Rule
  59(1) proviso and Notification 12/2024-CT, read 2026-12-25), from the August 2024 period and until
  GSTR-3B is recorded as filed; and a late invoice of a filed month in a later GSTR-1 and GSTR-3B
  (`ledgerly export gstr1-amendments` lists it, 3.1 of GSTR-3B has its tax). Both need the filed
  return to be recorded (`ledgerly gstr1-filed record`). The GSTR-1 tables, Tables 12 and 13 and the
  JSON of the later period do not hold the late invoice; a note on the screen says so.
- **DELIBERATE** (round s111) corrections of earlier returns in GSTR-3B rest on the books as they
  were on the day GSTR-3B of their month was marked as filed: the figures typed on the portal are
  not stored. Changes since then to ledgers and stock items are undone too; other masters are read
  as they are now. Without that day, or with a GSTR-1 between not recorded, GSTR-3B is refused by
  name.
- **NOT BUILT** (round s111) marking GSTR-3B as filed from the command line (the GST screen does
  it), and carrying a negative liability of one month to the payment of the next.
- **BUILT** (round s111) a company with a composition GSTIN and a regular one opens CMP-08 from the
  GST menu. Its list has every GSTIN, and choosing a regular one there opens its GSTR-1 and GSTR-3B;
  choosing the composition one there leads back.
- **DELIBERATE** (round s110) GSTR-3B refuses a voucher whose saved tax differs from what its
  masters now give, naming it. A head's tax shared over several rates goes by the largest fraction,
  and a note is taxed at the rates of its original document's date; no source read settles the
  first.
- **FIXED** (round s111) a sale, credit note or customer debit note on a taxable item saved with no
  tax line is a GSTR-1 mismatch and refuses GSTR-3B by name (`untaxed_supply.rs`). The sample
  company's four open sales bills (SI/0350, SI/0372, SI/0381, SI/0390) state their tax within the
  mock's totals, and every balance of 1 November is as before. **OPEN** a purchase with no tax line
  is not checked the same way, and the date of a reverse-charge supply under s.14 is not checked at
  a change of rate.
- **DELIBERATE** GSTR-9 is worked out for tables 4, 5 and 17 only, in the engine
  (`ledgerly_gst::gstr9`), the API (`Api::gstr9`) and the CLI (`ledgerly export gstr9`), with no
  screen. Sources, all read 2026-11-29 from cbic-gst.gov.in: FORM GSTR-9 in Notification
  74/2018-Central Tax (rows 4A-4N, 5A-5N, table 17 and the instructions) as amended by Notification
  12/2024-Central Tax para 39 (rows 4G1 and 5C1; 4H "Sub-total (A to G1 above)"; 5N "(4N + 5M - 4G
  - 4G1 above)"). 260 of the 261 Central Tax notifications in CBIC's list from 2018 on were read
  and searched for "GSTR-9" (the one not read, 19/2019-CT, predates 12/2024); 56/2019, 79/2020,
  31/2019, 30/2021, 14/2022, 22/2022, 38/2023, 20/2024, 13/2025 and 05/2026 change no table 4, 5 or
  17 row. The rows are the twelve months' GSTR-1 working added up (4A-4F, 4I, 4J, 5A-5F, 5H, 5I,
  17) with 4G from GSTR-3B 3.1(d); a month GSTR-1 cannot wholly place, books that begin inside the
  year, or a year not yet ended refuse the whole working. Not worked out, each a `#` line with its
  reason, never a figure: 4G1, and 4H which adds it, until the company records whether it pays tax
  as an e-commerce operator (`ledgerly gst-facts operator`, round s110; nil when it does not,
  refused when it does, as Table 15 is not worked out); 5C1 when the months' Table 14(b) cannot be
  placed, naming the voucher; 4G when a voucher holds back 3.1(d) of a
  month (since round s111 a month whose notes take 3.1(a) or 4(A)(5) below zero does not); 4K, 4L, 5J and 5K, the amendments made in returns filed, since GSTR-9 does not read
  the record of a filed GSTR-1 that round s110 added (4B-5F
  hold the books' figures as amended); and 4M, 4N, 5L, 5M and 5N, which add
  them. Tables 6 to 16 are figures of returns already filed or of the next year, and 18 is optional
  for FY 2025-26 on (14/2022 as extended by 38/2023, 12/2024, 13/2025 and 05/2026 para 56). No
  screen: no sample company holds a whole ended financial year and the mock has no GSTR-9 state.
  Amounts are to the paisa.
- **FIXED (round s110; see the line above)** GSTR-9 rows 4G1 and 5C1 were
  refused with the words "the books do not record an electronic
  commerce operator": since round s99 a sale names its operator and section, so 5C1 can be the
  year's Table 14(b) sales, and 4G1 (the operator's own side) needs the "I am an operator" setting
  the company lacked. `ledgerly export gstr9` now exits 3 when something in this year's books
  holds a part back.
- **DELIBERATE** GSTR-9C: its tables reconcile the annual return with the audited financial
  statements and the auditor's figures, which the books do not hold, so no row can be filled. Round
  s32 audit: its tables need the audited financial statements and the auditor's figures, which the
  books never hold; any row would be a figure the engine did not compute.
- **DELIBERATE** the create ledger form has one row more than the mock's compact one: a "More
  details: opening balance, party, bank and tax" link that opens the rest of the ledger master the
  help page "Ledgers" describes (help.tallysolutions.com/ledgers-in-tally/, read 2026-11-21); the
  State field is a list that names "(from GSTIN)" in its text where the mock draws a badge.
- **DELIBERATE** Balance sits after Bill-wise and Credit days, State is a list, GSTIN shows with Party
  details on, Credit days with Bill-wise on, Bill-wise is a checkbox and there is no City field
  (help page "Ledgers", help.tallysolutions.com/ledgers-in-tally/; index.html:1804-1812).
- **DELIBERATE** Alt+D Delete and Alt+Left / Right Change kind stay in the key bar; "Create {kind}"
  follows the tab; the filter is on every tab; ledgers are in name order; no Delete button under
  the list; Enter opens a ledger's vouchers; tabs are dimmed while a form is open.
- **DELIBERATE** open amounts carry their side ("1,18,000.00 Dr"); a bill with no due date shows a
  "No due date" badge; a credit or provisional stock value is marked.
- **DELIBERATE** `masters.empty` and `masters.items-empty` keep the filter box and More master kinds
  above the empty card; hiding them would strand a user on an empty kind.
- **LATER (AI)** `masters.suggested-ledger` (needs the assistant); the "Not supported yet" notice has no
  mock state because the sample engine never refuses a masters action.
- **DELIBERATE** `masters.create-item` is captured from the sample company: a company without
  inventory is not offered stock items (help page "Inventory Information",
  help.tallysolutions.com/docs/te9rel65/Creating_Masters/Inventory_Info/Inventory_Information.htm,
  read 2026-11-25).
- **DIFFERENT** (round s110) an item's dated GST entries are rows in the item form, not a History
  screen, and a saved entry changes only with "Correct a past entry" on.
- **FIXED (round s111; was NOT BUILT)** credit periods on opening bills in weeks, months or years
  (`2 w`, `3 m`, `1 y`; help.tallysolutions.com/set-up-receivables-and-payables-tracking-in-tallyprime/,
  read 2026-12-25), and bill names with a comma, typed in double quotes. **DELIBERATE** when the
  later month has no such day, the due date is asked for: no page gives the rule.

## Bank reconciliation (`bank.*`)

- **DELIBERATE** Export of the reconciliation statement (Ctrl+E on the Statement tab) writes CSV or
  XLSX through the report exporter. The capture's save dialog is scripted to a folder of the
  capture run, so the notice names that path, not the mock's /home/asha/Documents.
- **DELIBERATE** a long line ("... cheque 004512") wraps inside its column and the row grows to fit
  (the mock lets it run on under the amount column). Nothing is clipped or overlapped.
- **DELIBERATE** the card beside the statement says Reconciled or Not yet reconciled from the engine's
  Difference line being nil, in its own words ("The imported statement agrees with the balance as per
  bank"); the mock's "once the listed lines are posted" and "Review suggestions" button are not
  drawn: the statement lists the bank-side items the help page's reconciliation statement lists, and
  suggestions wait for the assistant.
- **DELIBERATE** "Reconciliation statement as of 20 Nov 2026" stays over the card: the as-of date is
  the engine's, and the subtitle's month alone would name the wrong day.
  The date follows the last voucher as vouchers are posted (round s110).
- **MATCHES** (round s30) the four tiles over the lines, the lines in a card with a rule under each,
  and a suggestion named by its voucher number. **DELIBERATE** the Matched tile counts the lines a
  person has accepted, and says how many more are suggested: the product sets a bank date only when
  the user does, and the mock counts the suggestions as matched.
  **FIXED (round s110)** Statement closing is the statement's own closing
  balance and Books the balance of the books on that same day
  (<https://help.tallysolutions.com/bank-recon-reports/>, read 2026-12-21); the tiles are read
  again after a voucher is saved, and Matched also counts lines in the books through another
  statement.
- **DELIBERATE** the key that changes account is C, not F4, which is Contra in this app.
- **FIXED (s21 round F)** the assistant's bank suggestions: a line the exact matcher leaves is
  asked about (`Api::bank_ai_suggestions`), with the open vouchers in its direction; the engine
  checks the row, the one voucher, that it was offered and that the amounts are equal, stores the
  suggestion as a draft (it lists in the review queue as a bank match, as the mock's q2), and
  accepting confirms it as AI suggested with the accept in the same commit
  (`Api::accept_bank_ai_match`). Skipping its line rejects it; a rejected or accepted line is not
  asked again. Every ask, refusal, accept and reject is in the AI activity log.
- **DELIBERATE** the side text of an AI suggestion is the engine's check ("Same amount as the voucher
  on the bank, N days apart"), never the provider's reason; the mock shows the model's words
  ("m.why"). A suggestion whose amounts differ is refused, not shown with a red check (the mock's
  "Amounts differ" line), so Accept is never live on a mismatch.
- **DELIBERATE** a suggestion is accepted or rejected one line at a time; nothing is accepted in bulk.
- **BUILT** (round s23) `bank.ai-suggestions`: with the assistant on, the "AI suggestions" tab (key
  A, or a click) lists only the lines the assistant has a suggestion for, and the focused waiting
  one shows a proposal card: the line's narration and where the assistant ran as chips, its
  confidence, "Matches RC/0219", the engine's reason, the line and voucher amounts, and the
  engine's checks (amounts equal, the voucher matched to no other line, the days apart). Y or
  Ctrl+A accepts, N or Alt+D rejects (Enter and S still do, as on All lines). The capture's sample
  moves RC/0219 to 14 Nov so the KSK INDORE line (the mock's L09) is six days from it and left
  to the assistant (`s23_bank_ai_tab`).
- **FIXED (round s48)** saved bank rules (mock `bank.rules`, `bank.rule-voucher`). The product's help
  makes vouchers from statement lines one at a time (F7, the ledger chosen, reconciled on saving),
  several at once with a ledger each or a Common Ledger (saved as optional), or one for several
  lines (Alt+F7), and describes no saved rule (help.tallysolutions.com/auto-create-vouchers/, read
  2026-12-07). **DELIBERATE** the rules are Ledgerly's own design and never post by themselves: a
  rule (narration pattern over the whole description, case ignored, `*` for any run; withdrawals,
  deposits or both; a ledger) is kept with the company as one audited setting; the first saved
  rule that fits a line no voucher explains marks it Rule with "Create payment to <ledger>"; Alt+C
  opens the voucher from the line with that ledger filled in; saved with it, the match is a rule
  match and the day book says "Bank rule"; another ledger makes an ordinary voucher. Alt+R lists,
  adds and removes rules; a cash or bank ledger, a missing ledger, a blank pattern or a repeated
  pattern is refused (`Api::bank_rules`, `add_bank_rule`, `remove_bank_rule`,
  `bank_rule_suggestions`; tests `s48_bank_rules`, `s48_bank_rules_screen`). The mock's L03 was a
  "rule" match to an existing voucher, which the matcher never makes; it is now an exact match.
  **DELIBERATE** a line a rule fits still counts under "Waiting for you" (the mock counts it as
  matched): no voucher exists for it until the person saves one.
  **FIXED (round s104)** several vouchers from marked lines (mock
  `bank.marked-lines`, `bank.multi-voucher`, `bank.multi-refused`). Page read 2026-12-20:
  <https://help.tallysolutions.com/auto-create-vouchers/> (transactions are selected, each gets a
  ledger in the Ledger Name column or all share a Common Ledger, one save makes the vouchers; they
  are optional vouchers regularised and reconciled with R; Alt+F7 makes one consolidated voucher
  for the selected entries). Space marks a waiting line with no suggestion; Alt+C with lines
  marked opens one dialog with a common ledger and a ledger per line (empty takes the common
  one); Ctrl+A saves every voucher and its match in one commit
  (`Api::vouchers_from_bank_lines`), each made as the one-line path makes it (it is the same
  preparation and the same `Api::plan_in` checks, numbered one after another), a withdrawal a
  payment and a deposit a receipt, dated its own line, a bill-wise ledger On Account, a cash or bank
  ledger refused; if any one is refused none is written and the message names the statement line.
  The reconciliation difference closes by the sum of the lines (`s104_bank_lines`,
  `s104_bank_multi_screen`). **DELIBERATE** the vouchers are regular and matched at once, as for
  one line, not saved as optional. **NOT BUILT** saving them as optional: the page matches them
  when they are regularised (R), the app has no regularise-and-reconcile step for an optional
  voucher, and an optional voucher posts nothing, so it could not be matched as if it did.
  **NOT BUILT** the consolidated voucher (Alt+F7): the page gives its amount as the total of the
  selected entries but not its date, nor the bank date when the lines are on different days, nor
  whether deposits and withdrawals may be mixed, so any choice would be a guess at a figure.
  **NOT BUILT** bill-wise details for the lines in the dialog (the page offers them from release
  7.1): a bill-wise ledger takes the amount On Account, as the one-line dialog does. The review
  queue lists exact suggestions only, so a rule suggestion is taken on the bank screen.
- **FIXED (round s32)** a voucher from a bank line (mock `bank.create-voucher`). The product's
  reconciliation screen has "C: Create Voucher" for a transaction under "Amount Not Reflected in
  Company Books", and after saving the line leaves that section
  (help.tallysolutions.com/article/te9rel61/Banking/new_voucher_bank_reconciliation.htm, read
  2026-12-06). Alt+C on a waiting line with no suggestion opens the dialog; Ctrl+A posts a payment
  (withdrawal) or receipt (deposit) dated the line's date and matches it to the line in the same
  commit (`Api::voucher_from_bank_line`), so the reconciliation difference closes by the line.
  **DELIBERATE** the key is Alt+C, the create key of the app's lists, because C changes account
  here (above). **DELIBERATE** the page names no fields, so what is filled in is ours: the ledger
  typed by name or alias, the narration from the line, the line's reference as the instrument
  number, a bill-wise ledger On Account (as voucher entry), and a cash or bank ledger refused as a
  contra. The product also offers a journal; ours makes a payment or receipt only.
- **LATER (AI)** the mock's "Needs a new ledger" tab, E (edit) on a suggestion, and the ANNAPURNA
  CANTEEN and MEHTA AGRO suggestions that post a new voucher: they come from the assistant. The
  mock's tab strip has no reconciliation statement tab; the app keeps its own.
- **FIXED (round s32)** (api, app, cli) the API's payment drafts (`stat_payment_draft`,
  `salary_tax_payment_draft`) made the bank line with no bank details, so a TDS, TCS or
  salary-tax payment saved from the TDS or payroll screen could never be matched to a statement.
  The product's Bank Allocations screen asks the Transaction Type (Cheque or e-Fund Transfer) with
  the Inst No. and Inst Date (<https://help.tallysolutions.com/record-payment-transactions/>, read
  2026-12-06); the "Cheque by default" seen in a search summary was not found on a fetched page,
  so no default is taken. The drafts now take the ledger paid from with its instrument
  (`PaidFrom`, `PaymentInstrument`) and refuse a bank ledger without a transaction type, or a
  transaction type on a ledger outside the bank groups. The TDS stat payment and the salary tax
  payment forms ask the transaction type, Inst No. and Inst date (mocks `tds.payment`,
  `tds.payment-no-mode`, `payroll.salary-tax-pay`, `payroll.salary-tax-pay-no-mode`), with the
  seven kinds of the voucher entry screen's Mode field; `tds pay` and `payroll salary-tax-pay`
  take `--mode`, `--inst-no` and `--inst-date`. The sample's workaround (`with_bank_details`) is
  gone: its tax payments are drafted with an Other transfer and its dollar contra is built with
  its bank details; the walk-all-samples test stays
  (`ledgerly-api/tests/s32_payment_draft_bank.rs`, `s32_salary_tax_payment_bank.rs`, the app's
  `s25_tds_screen` and `s26_salary_tax_screen`, the CLI's `s25_tds_cli`).
- **FIXED (round s32)** (app) the voucher entry screen gave bank details only to the account line of
  a single-entry payment or receipt whose Mode was typed: a blank Mode on a bank ledger saved the
  line with none, a contra between two banks or a journal line on a bank got none, and there was
  no Inst No. or Inst date field. The product's Bank Allocations ask the transaction type, Inst
  No. and Inst date for each bank line (<https://help.tallysolutions.com/record-payment-transactions/>,
  read 2026-12-06). A payment's or receipt's bank account now asks Mode, Inst No. and Inst date in
  the head (mock `payment.bank-instrument`); any other line on a bank opens "Bank details for ..."
  after its amount (mock `contra.bank-details`); a bank line with no transaction type is refused
  on Enter and on save with the bank named (mock `payment.bank-no-mode`), as no page names a
  default; a blank Inst No. or Inst date stays blank. An alteration loads and saves the three, and
  a changed Inst No. on a reconciled line asks Retain or Remove
  (`tests/s32_entry_bank_details.rs`).
- **FIXED (round s32)** (api, app) a sheet import posted a line on a bank ledger with no bank
  details, which the voucher entry screen now refuses and the matcher can never match. A
  transactions template now maps Transaction type, Inst No. and Inst date (our own columns: the
  import pages read do not list the transaction fields); a bank line with no type is an exception
  for its voucher with the row named (mock `ca.sheet-bank-no-type`), a type on a ledger that is
  not a bank account is an exception, and a blank Inst No. or Inst date stays blank
  (`ledgerly-app/tests/s32_sheet_bank.rs`).
- **FIXED (round s32)** (app) the bank screen marked a line matched only when it was matched in
  the same session: opened again, every line showed as pending and the matcher offered the
  confirmed ones again. A load now reads the books' confirmed matches
  (`tests/s32_bank_line_voucher_screen.rs`).
- **FIXED (round s32)** (engine data) a confirmed match set the bank date of the voucher's bank
  lines, and an alteration could then change that line's amount or ledger, or cancel or delete the
  voucher, with the match left standing: the reconciliation counted an amount the bank never
  showed. The product's page on bank status during voucher entry
  (help.tallysolutions.com/bank-status-during-voucher-entry/, read 2026-12-06) says that saving
  an altered reconciled voucher offers to retain or remove the bank date, and that for a voucher
  reconciled by linking "the reconciliation link with the bank transaction gets removed". So an
  alteration that removes the bank date from the voucher's bank lines now takes the match back
  in the same commit (a `MatchRemoved` event, shown in the audit trail as "Removed bank match"):
  the statement line is pending again and the reconciliation shows the voucher unreconciled. An
  alteration that keeps the bank date while changing the line's amount or ledger is refused with
  the statement line named, and any other alteration saves
  (`ledgerly-api/tests/s32_bank_line_voucher.rs`). DELIBERATE: cancelling or deleting a matched
  voucher stays refused, as that page says nothing of either.
- **FIXED (round s32)** (app) the alteration save did not ask Retain or Remove when a reconciled
  line's amount, ledger or instrument number changed, as the product does on that page. Saving
  such an alteration now asks "Reconciled voucher" (mock `receipt.alter-reconciled`): R removes
  the bank date, so the voucher is unreconciled again and a confirmed match is taken back; A
  retains it; Esc goes back with nothing saved (the product's B). A new mode on the same bank
  keeps the date without asking. A retained date for a line moved to another bank ledger is
  refused with the reason, and retaining it on a line whose confirmed statement match no longer
  agrees is refused by the engine with the statement line named
  (`tests/s32_voucher_alteration.rs`).
- **FIXED (round s32)** (sample) every line of the sample on a bank ledger carries bank details:
  the five uncleared November lines had none, so accepting the matcher's suggestions for PY/0315,
  RC/0215, PY/0316 and CT/0021, and RC/0219, was refused ("the voucher has no bank line to
  match"). Each now names the instrument the statement's own words give (NEFT, or Other for
  BILLPAY and ATM WDL), and the loader refuses a bank line without details
  (`ledgerly-sample/tests/s32_bank_details.rs`). The other sample companies had the same gap:
  the dollar contra (CT/0022) and the TDS and salary-tax payments now carry an Other
  instrument, not yet cleared (the payments through the drafts' own transaction type, below).
  Since round s110 a match no longer needs bank details on the voucher's line.
- **LATER (AI)** `bank.suggested-ledger` (a new ledger for unexplained lines).
- **LATER (AI)** the cloud prompt for bank lines: the cloud provider refuses (`match_bank_line`'s
  default). A line whose read failed is not asked again with the same provider and model
  version, so the refusal is logged once per line, not on every load (round G, tested; a read
  cancelled or failed on the network or the key is asked again).
- **DELIBERATE** `bank.default` shows the empty state because the fixture has no statement.
- **FIXED (round s110)** a line that two overlapping statements both hold is
  shown as in the books already; a second voucher from it is posted only after "This is another
  transaction" is ticked (<https://help.tallysolutions.com/faq-banking-tally/>, read 2026-12-21).
  **DELIBERATE** lines of two files are compared by balance, reference and count per day, and a
  file with the newest line first is accepted when its running balance proves the order: both are
  our own rules. **NOT BUILT** finding bank charges already booked twice.
- **FIXED (round s111)** `bank.in-books` has its app and mock captures.

## Payment, receipt, contra, journal (`payment.*`, `receipt.*`, `contra.*`, `journal.*`)

- Fixed in s22: the Account of a payment or receipt, and every contra line, lists only Cash-in-Hand
  and Bank Accounts ledgers (and their sub-groups), as help.tallysolutions.com/payments-and-receipts-tally
  and /record-contra-entry (read 2026-11-27) describe; the help pages do not say where the list opens,
  so it opens under the field as every other list.
- Fixed in s22: the top bar fits the 800 point minimum window; chips that do not fit are left out
  and the search words are truncated, rather than drawn past the right edge.
- **DELIBERATE** `payment.bill-wise` shows an empty narration behind the popup: the popup opens on the
  amount's Enter and takes the keyboard, so the narration can only be typed after it; the mock's
  "NEFT, against VL/861" is a filled narration the app does not write for the user.
- Fixed in s14: the `payment.default` capture ends mid-entry with the keyboard back on row 1, as the mock.
- **DELIBERATE** `payment.overdraft` shows the same state as the mock (narration typed, the warning that
  Mula Valley Co-op Bank goes below zero, shortfall 36,000.00); the warning's words differ: the mock
  names a per-company policy (Block, Warn, Allow) and says "no overdraft limit in its master", but the
  company has no such policy yet, so ours says so (a claim of a setting that does not exist would be false).
- **DELIBERATE** the mid-entry lilac fill is not drawn for a row the keyboard is not on: it would mislead.
- **DELIBERATE** the Mode is bare text once set but a box with a list while empty or focused; the
  mock's "NEFT / UPI" names two instruments the engine stores as one each.
- **DELIBERATE** group names keep the sample's capitalisation ("Direct Expenses").
- **DELIBERATE** a prefilled amount is selected when the keyboard arrives; a literal finer than a
  paisa is refused.
- **DELIBERATE** the purchase's input credit line is the engine's credit "before the 2B match": the
  s.16(2) conditions (bill in 2B, receipt, payment) cannot be known on a draft. A ledger without an HSN/SAC
  shows "Not computed" and the engine's reason, never a guessed figure; a reverse-charge purchase does too.
  A blocked credit is shown as "0.00 (n not claimable)".
- **DELIBERATE** the balance line can say "balance not shown": the API answers Unsupported, never zero.
- **DELIBERATE** the note's "Invoiced on SI/0412, 14 Nov 2026: 67 set of ..." line lists only the
  quantity invoiced (the pages read ask for the original invoice number and date and say nothing about
  showing a quantity; it is our choice). It does not subtract earlier notes, so it does not stop a
  second return of the same goods, and it shows nothing while the invoice is not found (a half-typed
  number is not an error).
- **DELIBERATE** a debit note goes back to the supplier, as a purchase return is a Debit Note against
  the supplier in the accounting product; a note is titled "Credit Note" or "Debit Note".

### Bill-wise details on every voucher kind (round s25)

- Built in s25: the bill-wise details open on a payment, receipt, contra and journal line (and a
  memorandum or reversing journal's) whose ledger tracks bills, after the line's amount (and its
  cost centres). Under the party's open bills a second table takes Other references typed by hand,
  of the four types the Bill-wise Details screen lists (New Ref, Agst Ref, Advance, On Account;
  help.tallysolutions.com/article/Tally.ERP9/sales/sales-of-goods-services-tally.htm, read 2026-11-29; Advance and Agst Ref also in
  help.tallysolutions.com/advances-received/, read 2026-11-29); a type is typed as any start of
  its name. Mock `journal.bill-wise`. Before s25 a journal line of a bill-wise ledger was refused
  at the pick as not supported.
- **DELIBERATE** an open bill on the same side as the line (a credit to a supplier whose bill is
  open on the credit side) takes no amount: the engine settles a bill only from the opposite side
  (`ledgerly_engine::bills::validate_bill_refs`), so a further amount to that bill is a New Ref.
  Its "Left open" row shows the whole open amount.
- **DELIBERATE** a New Ref, Agst Ref or Advance needs a name, and an Agst Ref typed by hand must name
  a bill open for the party; On Account takes no name. Enter on an empty type with nothing typed
  leaves the whole line On Account, as before. An Agst Ref typed by hand on a bill listed above is
  sent to that bill's row, and one on a bill of the line's own side is refused with the reason.
- **DELIBERATE** the app draws the empty Type box of the next reference under the typed ones (the
  keyboard is on it); the mock's `journal.bill-wise` shows only the hint row there. The popup's
  words are English only, like the bill and cost-centre popups before it.
- **FIXED (round s32)** a due date or credit days per reference: "Due Date or Credit Days" in the
  Bill-wise Details screen (help.tallysolutions.com/docs/te9rel49/03_VOUCHER_ENTRY_IN_TALLY/01_Accounting_Vouchers/Print_Pymt_Rcpt_JV_Due_Date.htm,
  read 2026-12-06; for New Ref, Agst Ref and Advance). A New Ref or Advance typed here asks it
  after the name, in a "Due or days" column: a number is credit days ("30 days"), a date the due
  date (dd-mm-yyyy), saved on the bill allocation; anything else is refused and Enter stays. A hand
  typed Agst Ref is never an open bill's (those have their own rows), so it asks none. Mock
  `journal.bill-wise`; `ledgerly-app/tests/s25_entry_bill_refs.rs`. Two assertions of that file
  changed: Enter after a New Ref's or Advance's name now goes to the due date, then the amount.
- **NOT BUILT** a Dr or Cr per reference: each reference takes the line's side. No page read shows
  a Dr/Cr column on the Bill-wise Details screen (the due-date page above names none), so the
  column waits on a page that shows it.

### Interest calculation (round s25)

- Built in s111: interest on a ledger's balance or bill by bill (`ledgerly-engine/src/interest.rs`),
  its settings (`interest.ledger.<id>`, screen "Interest calculation", `ledgerly interest`) and the
  reports Interest Receivable and Payable and Ledger Interest. The help settles more than the
  earlier rounds took from it (read 2026-12-25): the rate is for the period "from the Interest Style
  list in the Per field" (te9rel49, Advance Mode), so interest is balance x rate x days / days of
  the style; and the day count follows from the example of an invoice of 50,000 and a receipt of
  20,000 on one day, where "you can include the invoice amount and exclude the receipt for that
  day's interest calculation" (help.tallysolutions.com/interest-calculation-tally/).
- **DELIBERATE** the period's last day is counted; a day of a calendar year is counted over 365 or
  366 by the year it is in; under a 30-day month the actual days are divided by 30; each line is
  rounded by itself and the report says so; a rate past the due date starts on a day number the user
  gives (1 is the day after it); post-dated vouchers count from their date, as in the ledger; every
  ledger with settings is listed rather than one group's. No page shows a worked figure in text, so
  none of these was checked against a figure of the product.
- **REFUSED** a February day under the calendar-month style (the help gives "30 or 31 days"); a bill
  with no due date under a rate past the due date; an amount on account on a side that bears
  interest, when interest is bill by bill; a ledger kept in a foreign currency and a bill in one; a
  part-paisa figure when no rounding is chosen; different own-day settings on a ledger whose group
  does not tell which side adds to it (a bank).
- **NOT BUILT** interest on the bank's dates (Bank/Reco Date), settings overridden on one voucher (a
  bill can be marked as bearing no interest), interest past due counted back to the bill's date, a
  voucher that fills in the interest (it is entered by hand), compound interest, and the report by
  group.
- **OPEN** the help's pictures of these reports were not used: rule F5 excludes screenshots.

### Cheque register and cheque printing (round s25)

- Built in s25: cheque ranges per bank account (From Number, To Number, Name of Cheque Book, as
  help.tallysolutions.com/cheque-payments-set-up/, read 2026-11-29), kept as a `SettingChanged`
  event (`cheque.ranges`); `ledgerly cheque-range list|add|remove` and `Api::add_cheque_range`.
  A range must lie on a bank account, run upward and share no leaf with another range.
- Built in s25: the Cheque Register (`ledgerly-reports/src/cheque_register.rs`), one row per bank
  account with a range or an issued cheque, with Available Cheques, Unreconciled, Reconciled,
  Cancelled and Out of Period, as help.tallysolutions.com/tally-prime/banking-utilities/cheque-register/
  (read 2026-11-29). It opens from the report menu and the palette ("Cheque Register") and
  `ledgerly export cheque-register`. Available is "not supported" for a bank with no range.
- **DELIBERATE** against the mock's `cheque-register.default`: the count headings sit at the right
  over their counts (the mock leaves them at the left), and the engine's note is at the foot of the
  page, as in every report drawn in the generic look.
- **DELIBERATE** the page names the columns but gives no rule for them. Ours: a cheque is Out of
  Period when its cheque date (else the voucher date) is outside the report period; else
  Cancelled when its voucher is cancelled; else Reconciled when the bank date is set; else
  Unreconciled. A cheque on an optional voucher falls in no column but still uses its leaf.
- Built in s25: a cheque printed to PDF from a user-defined layout (`ledgerly cheque-layout set`,
  `ledgerly print-cheque`, `Api::print_cheque`). The layout gives the cheque's width and height
  and, for the date, the payee, the amount in words and the amount in figures, a spot in mm.
- **DELIBERATE** the layout's field names are ours (the product's appear only in screenshots) and
  nothing has a default: a bank with no layout, or a cheque with no cheque date, is refused with
  the reason. The date prints DD-MM-YYYY. The payee is the favouring name, else the one debit
  ledger's name.
- Built in s25: the Cheque books screen in the app (palette, "Cheque books";
  `crates/ledgerly-app/src/screens/cheques.rs`; mock states `cheque-book.*`). It lists each range
  with the engine's leaf count and each bank account's layout size. Alt+C sets a range, Alt+D
  removes the one on the cursor, Ctrl+Enter alters the layout of its bank and Ctrl+P prints a
  payment's cheque, by voucher number, to a PDF where the save dialog says. A range set here makes
  the register's Available column count.
- **DELIBERATE** the help page above sets the range and the cheque dimensions on the bank
  account; we keep them together on one screen, and the payment to print is named by its voucher
  number. A number that names no voucher, or more than one,
  is refused. The layout form takes whole millimetres, filled from the stored layout and empty when
  none is stored; every field empty clears it.
- **NOT BUILT** the built-in bank formats (no source gives their dimensions), the cheque
  alignment (Horizontal, Vertical-Centre, Vertical-Left, Vertical-Right) and the company name on
  the cheque; the cheque prints to a PDF only (round s49 sends report and voucher previews to a
  printer; the cheque form has no preview card yet).
- **NOT BUILT** the Blank column and marking a leaf blank or cancelled without a voucher: no page
  read gives the fields such a mark keeps. Also not built: drilling from a register row to its
  cheques, and the cheque status view.

### Cost centres (round s25)

- Built in s25: the Cost Category Summary, a Cost Centre Break-up (a centre's ledgers by ledger group)
  and a Ledger Break-up (a ledger's centres in each category), from the report engine
  (`ledgerly-reports/src/cost_centres.rs`), as help.tallysolutions.com/tally-prime/financial-controlling/cost-centre-or-profit-centre-tally/
  and /docs/te9rel65/Reports/MIS_Reports/Cost_Category_Summary.htm (read 2026-11-29) describe. The CLI
  writes each one as CSV or XLSX: `ledgerly export cost-centres FILE --from --to [--centre NAME
  [--category NAME] | --ledger NAME] --out PATH`.
- **DELIBERATE** a voucher line's cost allocations must add up to the line in each cost category they
  use, or the voucher is refused (`validate_voucher`). The help pages read (allocate-payments-to-cost-centre,
  cost-centre-allocation-tally, read 2026-11-29) do not say whether part of a line may stay unallocated;
  the XML import already refuses such a line (`CostSumMismatch`), and a part left out would make a
  centre's break-up disagree with the ledger without saying so. The reports refuse a category whose
  allocations exceed the line.
- **FIXED (round s111)** cost centre classes (help.tallysolutions.com/cost-centre-class/ and
  .../te9rel65/Creating_Masters/Accounts_Info/Cost_Centre_Class.htm, read 2026-12-25): made on the
  Cost centre classes screen or `ledgerly cost-class`, and used in a line's cost centres in the
  accounting voucher screens. **DELIBERATE** the percentages of each cost category must come to 100
  (no page says so; the parts of a category must add up to the line), and a split that is not whole
  paise is refused, as no page says how it is rounded.
- **NOT BUILT** a class chosen once for the whole voucher, with the parts given without the
  allocation screen (F12 "Select Cost Centre/Class"), and classes in the item invoice's cost
  centres.
- **FIXED (round s39)** Auto Column on the profit and loss (mock `profit-and-loss.auto-column`,
  `.monthly`, `.monthly-unsupported`): Alt+N lists None, Monthly and Quarterly (Daily added in round s43)
  (help.tallysolutions.com/profit-and-loss-statement-tally/, read 2026-12-07: "Profit & Loss A/c >
  Alt+N (Auto Column)", "Select Quarterly in the Auto Column field"). The engine runs the report once
  per month or per quarter of the financial year, clipped to the period
  (`ledgerly_reports::columns`, `params::quarter_periods`; tests `s39_monthly_columns.rs`,
  `s14_print_text.rs`, app `s39_auto_column.rs`). Comparative periods go the same way in the engine.
  Ours, because the page does not say what a column holds: each column is the report for its period
  alone with its own opening and closing stock; the account is drawn and printed one figure per line
  under each period (the two-sided form has room for one); a line worded by the sign reads both
  wordings ("Net profit c/o / Net loss c/o") with Dr or Cr saying which; Enter on a row opens it over
  the whole period in one column.
- **FIXED (round s100)** a company whose opening stock is a
  Stock-in-Hand ledger's opening balance: the ledger carries dated closing values
  (`Ledger::closing_values`), entered in its alteration screen while the company does not value its
  stock items (mock `masters.ledger-closing-stock`, `-error`), and `ledgerly_reports::hand_stock`
  gives the Profit & Loss A/c, Balance Sheet, Ratio Analysis, Funds Flow and Auto Column one stock
  figure. Sources and choices are in that module's docs (help.tallysolutions.com/stock-items-faq/
  and /stock-valuation-faq/, read 2026-12-20).
- **DELIBERATE** a date with no closing value entered is refused, naming the ledger and the date to
  enter: no page says what the stock is on such a date, and nothing is carried forward by guess.
  Values beside valued stock items (the sample company's shape) are refused too, because the stock
  would count twice; so the sample company's months after the first stay refused.
- **NOT BUILT** dated closing values from the live pull and the file import (no source read gives
  their tags, looked for again 2026-12-25: the stock valuation FAQ describes only the entry; a pull
  again keeps the ones typed here). The app capture of the mock's
  `profit-and-loss.monthly` waits for a capture fixture that enters values.
- **FIXED (round s41)** Auto Column on the trial balance (mock `trial-balance.auto-column`,
  `.monthly`): Alt+N lists None, Monthly and Quarterly (Daily added in round s43), as on the profit and loss. Sources, read
  2026-12-07: the Balance Sheet page (help.tallysolutions.com/balance-sheet-tally/) offers "Alt+N
  (Auto Column)" for "Monthly, Weekly, Fortnightly, and so on"; the Dashboard FAQ says "Closing
  Balance is a cumulative balance for each month". The Trial Balance page does not mention Auto
  Column, and no page says what a column holds or how a row nil in one column reads. Ours, because
  they are silent: each column is the single report as of the column's last day, in its Debit and
  Credit pair; the rows are every row any column shows, in the single report's order (the engine
  builds every column with its nil rows kept and flagged, so no order is guessed); a column where
  a row is nil is blank there (`ledgerly_reports::columns::{trial_balance_columns,
  merge_kept_rows}`; tests `s41_sheet_columns.rs`, app `s41_tb_auto_column.rs`). The table scrolls
  sideways when the pairs do not fit. The app capture shows the sample's whole year; the mock shows
  Aug to Nov of the profit and loss's what-if.
- **FIXED (round s41)** Auto Column on the balance sheet (mock `balance-sheet.auto-column`,
  `.monthly`), from the same Balance Sheet page (help.tallysolutions.com/balance-sheet-tally/, read
  2026-12-07: "Alt+N (Auto Column)", "Monthly, Weekly, Fortnightly, and so on"; silent on what a
  column holds). Ours: each column is the balance sheet at the column's end, the closing stock
  valued that day; the rows are every row any column shows; the Profit and Loss A/c, which takes
  its side from its sign, is listed on each side it stands on; a column where a row is nil is
  blank. Every column is checked against the single report for its date and a column that
  differs refuses the report, never shows (`ledgerly_reports::columns::balance_sheet_columns`;
  tests `s41_balance_sheet_columns.rs`, app `s41_tb_auto_column.rs`). The app draws one figure per
  row under each month, liabilities then assets, as the mock does.
- Round s41: the group summary's Monthly and Comparative columns are built in the engine and the
  API (`ledgerly_reports::columns::group_summary_columns`, test `s41_sheet_columns.rs`): each column
  the closing balances one level down at the column's end in its Debit and Credit pair, checked
  against the single report as the balance sheet's are.
- **FIXED (round s42)** Alt+N on a group's drill (mock `balance-sheet.group-auto-column`,
  `.group-monthly`): the head's Auto Column button and the key bar name it, as the mock does. The
  drill is the group ledgers report (GSTIN, Opening, Debit, Credit, Closing), which has no columns;
  with Monthly or Quarterly it shows the group summary's columns above (one level down, a Debit and
  Credit pair per column), and None brings the group ledgers back
  (`s41_tb_auto_column.rs::a_groups_drill_shows_its_group_summarys_columns_and_none_brings_it_back`).
  Ours (the pages are silent): a ledger or group opened from any report with Auto Column (the
  trial balance, the balance sheet, a group's drill) opens in one column, since the ledger and
  group ledgers reports have no columns; before round s42 the trial balance's and balance sheet's
  drills passed Monthly on and the engine refused them. Tests (round s43, each seen failing with
  the one-column line reverted): `s41_tb_auto_column.rs::enter_on_a_ledger_of_the_monthly_trial_balance_opens_its_vouchers_in_one_column`,
  `::enter_on_a_ledger_of_the_monthly_balance_sheet_opens_its_vouchers_in_one_column`,
  `::enter_on_a_group_of_the_monthly_balance_sheet_opens_its_ledgers_in_one_column` and
  `::enter_on_a_ledger_of_a_monthly_group_summary_opens_its_vouchers_in_one_column`.
- **FIXED (round s58)** in the engine, the group ledgers report's Monthly and Comparative columns:
  each column repeats the report's own columns (GSTIN, Opening, Debit, Credit, Closing) for its
  period, opening on its first day and closing on its last; a sub-group nil in a column is blank
  there (`ledgerly_reports::columns::group_ledgers_columns`, through `Api::report`). Source, read
  2026-12-08: the How to Use Reports page (<https://help.tallysolutions.com/working-with-reports/>):
  "Press Alt+N (Auto Column) to repeat the columns of the current report". Ours, the page being
  silent: GSTIN repeats with the other columns, as the page's words say. The app's group drill
  keeps showing the group summary's columns (round s42, above). Tests (seen failing, logs in
  `s58-seen-failing/`): `rp5_ledger.rs::monthly_group_ledgers_repeat_opening_debit_credit_and_closing_per_month`,
  `::monthly_group_ledgers_chain_and_agree_with_the_single_report`,
  `ledgerly-api/tests/s58_group_ledgers_columns.rs`.
- **FIXED (round s108; screens, mock and Hindi added in the second part)**
  group companies and the Auto Column choice Member Companies on the Trial Balance, the Balance
  Sheet and the Profit & Loss A/c (`ledgerly_reports::members`, `ledgerly_api::GroupCompany`).
  Sources, read 2026-12-21: the group company page
  (<https://help.tallysolutions.com/tally-prime/tally-company/group-company-tally/>): two or more
  members with the same base currency symbol and formal name, "uniform ledger accounts and
  masters" advised, members added or removed on alteration (never fewer than two), changes
  "effective only after you reload", deleting the group "does not delete the member companies",
  reports consolidate "without affecting their individual transactions", Alt+N Member Companies
  compares the members; the Balance Sheet page (<https://help.tallysolutions.com/balance-sheet-tally/>):
  "compare the Balance Sheet of your Group company along with its member companies"; the older
  product's page (<https://help.tallysolutions.com/docs/te9rel53/Maintaining_Company_Data/Maintaining_Group_Company/Creating_and_Altering_Group_Company.htm>):
  "Entering a transaction is possible only in the member companies, and not group company". Not
  readable: the Profit & Loss page at `/profit-and-loss-tally/` (404), the vendor's consolidation
  article (403). The Trial Balance page says nothing of groups. The pages are silent on ledgers of
  one name in two members, on balances between members, on financial years and on closing stock;
  ours: rows are matched by kind and the names from the top row down (a ledger of one name under
  different groups stays two rows; two rows with one place in a member refuse), balances between
  members are NOT removed (said on every group report), the group holds no books (no voucher,
  master or return), a company here has no base currency of its own so members cannot differ in
  it, each member is opened for reading only at every report (so nothing is stale) and each
  member's own figures are summed (closing stock included; in the Trial Balance side by side, so a
  ledger with a balance on both sides shows both and nothing is set off, round s110),
  the dates must not precede the group's
  start or a member's books, and a member that is missing, password-protected, newer, damaged, in
  use by another program, in need
  of the upgrade on open or under security control (a group cannot sign in) refuses the report
  naming it. The Profit & Loss A/c's two totals are worked from the members' totals when one makes
  a profit and another a loss. Print of a group report is refused in words; export is CSV and
  XLSX. Screens (second part): the cold-start company picker lists the group files
  (`*.ledgerly-group`) of the data folder `~/Documents/Ledgerly` under the companies, marked
  "Group company" with the members named; Ctrl+Shift+N creates (name, start date typed
  DD-MM-YYYY, members marked from the listed companies), Ctrl+Enter alters, Alt+D asks and deletes
  (the question says only the group file goes and the members are not touched), Enter opens. The
  three reports run on a file job through `GroupCompany::report`; keys 1, 2, 3 choose the report,
  Alt+N lists None and Member Companies, Ctrl+E and Ctrl+Shift+E export, Ctrl+P is refused in
  words. A group open has no company open, so the shell answers voucher, master and return keys in
  words ("needs a company"). Mock: `start.groups`, `start.group-delete-ask` and the `group.*`
  states with Hindi twins. Round s109 (below) built what the next three items left open: the
  period, the F3 switch and the Hindi refusals. NOT DONE or not verified: the sides (Dr, Cr)
  and column wording in the mock are the engine's by construction but were not compared with an
  app capture; nothing was built, run or captured from the app.
  Tests: `ledgerly-reports/tests/s108_members.rs`, `ledgerly-api/tests/s108_group_company.rs`,
  `ledgerly-app/tests/s108_group_list.rs`, `ledgerly-app/tests/s108_group_screens.rs`.
- **FIXED (round s109)** the group company's period, the F3 switch
  and the refusals in Hindi (mock `group.period`, `group.period-refused`,
  `group.period-refused-member`, `start.switch-groups`, each with a Hindi twin). Ours, the pages
  being silent on all three (the group company page,
  <https://help.tallysolutions.com/tally-prime/tally-company/group-company-tally/>, read
  2026-12-21, names the reports and Member Companies and says nothing of periods, of the switch or
  of language): Alt+F2 (and F2, as on the other reports) opens the From and To field, filled with
  the period on screen, Enter applies, Esc cancels; the as-of date is the period's end; the
  sub-title shows the dates, also on a refusal; export writes the period on screen; dates that are
  not a date or a start after the end stay in the field with words under it. The API's refusals
  (before the group starts, before a member's books) are shown; the first member whose books begin
  after the day asked is named. F3 on a group's report puts the switch over it, listing the
  companies of the data folder and the opened lately, then the group companies; from a company the
  shell's switch lists the groups under the companies too; Enter opens either (a group from the
  switch goes back with Esc to where F3 was pressed, a group from the picker lists the picker);
  Ctrl+Enter (alter) and Alt+D (delete) a group are the picker's keys and do nothing on the switch.
  Hindi: `GroupCompany::new`, `report_typed` and `export_typed` give typed refusals
  (`GroupFault`, `GroupRefusal`, `MemberFault`, `MemberRefusal`) with the member's or the group's
  name; the screens word them from `en.toml` and `hi.toml` (`s109.group.*`), so no screen matches
  on English text; `report`, `export` and `consolidate` still give the English `Unsupported` they
  gave. What stays English by decision: a reason from a member's own report (the engine's words,
  shown after the sentence that names the member), the file system's words in a refused file, and
  the report's own column headings and row names (the words Particulars and Total are translated).
  NOT DONE or not verified: the Hindi words
  are unsourced like the rest of the file; nothing was built, run or captured from the app.
  Tests: `ledgerly-api/tests/s108_group_company.rs` (typed kinds, added),
  `ledgerly-app/tests/s109_group_period.rs`, `ledgerly-app/tests/s109_group_switch.rs`,
  `ledgerly-app/tests/s109_group_hindi.rs`.
- **PARTLY FIXED** (round s110) in the engine: a scenario by voucher types adds memorandum,
  reversing journal and optional vouchers to the trial balance, balance sheet, profit and loss,
  ledger, group and budget reports; the trial balance takes a ledger or group filter and the ledger
  report a voucher type filter. **STILL UNSUPPORTED**: a reversing journal dated before the report
  date (its last applicable date is not stored); provisional vouchers that move stock where stock is
  valued; outstandings, cost centres, cheques, cash flow, stock reports and the day book under such
  a scenario; filters on the other statements.
- **FIXED (round s111)** the scenario master and its choice on the reports: Scenarios in the palette
  (create, alter, remove; T, B and P open a statement under it) and Alt+S on the reports the engine
  supports. A scenario is kept as the setting `scenario.masters`. The product adds a scenario as a
  new column with Show Variance (Alt+C, help.tallysolutions.com/scenarios/, read 2026-12-25); here
  the whole report is under it. **NOT BUILT**: that column and its variance; a scenario without the
  actual vouchers (the page says to keep Include actuals at Yes); a screen for the ledger, group and
  voucher type filters. The cases listed as STILL UNSUPPORTED above stay so.
- **FIXED (round s101)** the Auto Column choice Stock Valuation Methods
  on the Profit & Loss A/c and the Balance Sheet (mock `profit-and-loss.methods`,
  `profit-and-loss.methods-refused`, `balance-sheet.methods`). Sources, read 2026-12-20: the Balance
  Sheet page (<https://help.tallysolutions.com/balance-sheet-tally/>): "Select Stock Valuation
  Methods in the Auto Column field", "Press the right arrow key to view all the valuation methods",
  methods named FIFO, LIFO, Average Cost and Average Price; the Profit & Loss page
  (<https://help.tallysolutions.com/profit-and-loss-statement-tally/>): the report "for two or more
  valuation methods ... in separate columns"; the Stock Valuation FAQ
  (<https://help.tallysolutions.com/stock-valuation-faq/>): the Stock Summary's Auto Column shows
  values under each costing method "alongside the default"; the valuation methods page
  (<https://help.tallysolutions.com/stock-valuation-methods-tally/>): an item may have a costing
  method of its own. Ours (`ledgerly_reports::valuation_columns`): the first column is the report as
  it stands, then FIFO, Average Cost and Last Purchase Cost, each with every item valued by it for
  the closing and the opening stock (the pages do not say how an opening stock is valued; a period's
  opening is the stock of the day before under the same method); the valuation is the program's own
  run over books whose items all carry the method. A method that cannot value an item refuses the
  report naming both; a company that enters its closing stock by hand, or has no stock items, is
  refused and not offered the choice. Headings and the list entry are in English and Hindi. It is
  one choice of Auto Column, so it is not combined with the months or quarters (the pages give no
  way to). Tests: `ledgerly-api/tests/s101_valuation_columns.rs`, `s100_hand_closing.rs`, app
  `s39_auto_column.rs`.
- **BUILT (round s106, not compiled or run locally)** Auto Column Stock Valuation Methods on the
  Stock Summary. Sources, read 2026-12-21: the Stock Valuation FAQ
  (<https://help.tallysolutions.com/stock-valuation-faq/>) and the Stock Summary page
  (<https://help.tallysolutions.com/stock-summary/>) say Alt+N, then Stock Valuation Methods in the
  Auto Repeat Columns screen, and that the report then shows the value of stock under each method
  with the default; the valuation methods page
  (<https://help.tallysolutions.com/stock-valuation-methods-tally/>) only names the report. None
  lists the columns, says whether a quantity or rate repeats, which rows carry them, what Enter
  does, or what print and export hold. So, ours (**DELIBERATE** where the pages are silent): the
  report as it stands, then one column of the closing value for FIFO, Average Cost and Last
  Purchase Cost (LIFO, Average Price and Standard Cost stay out as on the profit and loss), on
  every item row, every godown row and the total; no quantity or rate is repeated. The figures
  come from s101's valuation (`books_valued_by`, then the same `stock_summary_by_item`), so each
  column's total is the closing stock the Profit & Loss A/c and the Balance Sheet show under that
  method for the same date. A method that cannot value an item leaves that item's cell, and the
  column's total, refused naming the item; the other columns and the other items' cells still
  show, and no total leaves an item out. The Alt+N list on the summary is None and Stock Valuation
  Methods (no days, months or quarters), and only for a company with stock items. The summary has
  no stock-group rows, and Enter on an item opens nothing (no item report exists yet), so drilling
  loses no column. Export (CSV, XLSX) carries the columns; print of the summary is refused in
  words (it has no print layout). Tests: `ledgerly-api/tests/s106_stock_summary_methods.rs`, app
  `s106_stock_auto_column.rs`. Mock states `stock-summary.auto-column`, `.methods`,
  `.methods-refused` and `hi.stock-summary.methods`, captured. Still not built: the methods LIFO
  and Average Price of the Balance Sheet page (LIFO is deliberately not offered, spec 6.4).
- **FIXED (round s43)** Auto Column's Daily choice on the profit and loss, trial balance, balance
  sheet and a group's drill: a column per day of the period, each holding what that report's
  Monthly column holds, headed by its date alone (`ledgerly_reports::params::day_periods`; tests
  `s43_daily_columns.rs`, app `s41_tb_auto_column.rs::daily_trial_balance_shows_each_days_closing_balances`,
  `::daily_columns_follow_a_new_period`, `::daily_balance_sheet_and_group_drill_show_each_days_closing_balances`
  and `s39_auto_column.rs::daily_shows_each_day_of_the_period_alone`, each seen failing). Source,
  read 2026-12-07: the Balance Sheet page (help.tallysolutions.com/balance-sheet-tally/): "You can
  choose different time periods such as daily, weekly, monthly, quarterly, and so on". A day
  bounds itself. No column limit: measured in round s43, the sample company's 234 days (1 April to
  20 November 2026) as a Daily trial balance and a Daily balance sheet took 33 s of wall time for
  six capture shots (both reports in three themes, debug build, app start included). A table of
  figures alone in more columns than the card holds at 96 points scrolls sideways rather than
  cutting its figures short (`generic.rs` `NARROW_FIGURE`, test `s43_wide`, seen failing). Mock
  state `trial-balance.daily` (round s44) shows a Daily table; a table that scrolls sideways keeps its
  label column at 200 px so a ledger's name stays whole, as the mock's does (`generic.rs`
  `ordered_spans` `fill_min`, test `s43_wide::a_table_that_scrolls_sideways_keeps_its_label_wide`,
  seen failing: `s44-seen-failing/wide-label.log`).
- **NOT BUILT** Auto Column's Weekly, Fortnightly and 4 Week Month choices. The Balance Sheet
  page and the Cash Flow page (help.tallysolutions.com/tally-prime/accounting-financial-reports/cash-flow-and-projection-report-tally/,
  read 2026-12-07) name weekly and fortnightly columns, and the Tally.ERP 9 Group Outstandings
  page (help.tallysolutions.com/docs/te9rel65/Reports/MIS_Reports/Group_Outstandings_Report.htm,
  read 2026-12-07) adds 4 Week Month, but none says on which day a week or a fortnight starts, and
  a column starting on another day than the product's would show other figures under the same
  heading. Waits for a source (or an observation of the product). Round s44: the TDL reference's
  Auto Column page (help.tallysolutions.com/article/DeveloperReference/tdlreference/reports_printing_and_validation.htm,
  read 2026-12-07) lists the periodicities "Month", "3 Month", "6 Month" and "Year" in its sample
  and sets each column's From and To dates "based on the Periodicity Method", but names no week
  or fortnight periodicity and does not say on which day one starts; still NOT BUILT.
- Read again 2026-12-25 (Balance Sheet, Profit & Loss, Cash Flow, Receipts and Payments, Cash/Bank
  Book and the TDL Auto Column example): still no page says on which day a week or a fortnight
  starts. The Cash Flow page only shows it in a screen picture, which rule F5 keeps out of use.
- **FIXED (round s111)** Auto Column's Half Yearly and Yearly. The TDL reference's example
  "Incorporating Auto Column Feature to Trial Balance report"
  (help.tallysolutions.com/article/DeveloperReference/tdlreference/reports_printing_and_validation.htm,
  read 2026-12-25) lists Quarterly, Monthly, Yearly and Half Yearly with the periodicities "3
  Month", "Month", "Year" and "6 Month", each starting at `$$LowValue`, "the beginning date of the
  Current Period". Read here as the financial year: a half is April to September or October to
  March, a year is a financial year, each clipped to the report's period. Not offered on a ledger's
  Monthly Summary, whose list stays None and Quarterly.
- **FIXED (round s44)** the Ledger Monthly Summary (mock `balance-sheet.ledger-monthly`): F6 on
  a ledger's vouchers opens it over the same period: an Opening Balance row, then each month with
  the Debit and Credit of its vouchers and the Closing Balance at its end, the first and last
  month clipped to the period; Enter on a month opens the ledger's vouchers for that month alone.
  Sources, read 2026-12-07: the Cash/Bank Book page (help.tallysolutions.com/cash-bank-book-tally/):
  drilling down from a ledger opens the Ledger Monthly Summary, with the Debit and Credit amounts
  of the vouchers and the closing balance of each month; the Accounting FAQ
  (help.tallysolutions.com/accounting-faq/): "Press F6 (Monthly) to view the monthly summary".
  Engine `ledgerly_reports::ledger` (`ColumnSpec::Monthly` on ledger vouchers), tests
  `ledgerly-reports/tests/rp5_ledger.rs::ledger_monthly_summary_*` and app
  `s41_tb_auto_column.rs::f6_on_a_ledgers_vouchers_opens_its_monthly_summary`,
  `::the_monthly_summary_shows_each_months_debit_credit_and_closing`,
  `::enter_on_a_month_of_the_summary_opens_that_months_vouchers` (seen failing:
  `s44-seen-failing/ledger-monthly-*.log`). The Opening Balance row is ours (the ledger vouchers
  report's own), so the closings follow on from a figure on the page; the pages name no total.
- **FIXED (round s47)** a name longer than the 240 px label column of a table that scrolls
  sideways wraps onto more lines, as the mock's `trial-balance.monthly` wraps "Mula Valley Co-op
  Bank, current account": its line grows by the mock's 19 px text line for each further line, and
  the lines below follow it (`report_view/generic.rs`, `row_heights`; test
  `w2_report_table_look::a_long_name_in_a_table_that_scrolls_sideways_wraps_onto_a_second_line`,
  seen failing: `s47-seen-failing/app-wrap.txt`). A table that fits the card still cuts a long
  label with "..." and shows it whole on hover, as before.
- **FIXED (round s57)** the Ledger Monthly Summary's Auto Column, Quarterly, and Show Total
  Column (mocks `balance-sheet.ledger-monthly-auto-column`, `.ledger-quarterly`,
  `.ledger-quarterly-configure`, `.ledger-quarterly-total`). The Cash/Bank Book page
  (<https://help.tallysolutions.com/cash-bank-book-tally/>, read 2026-12-08), "Compare Data Using
  Cash/Bank Book": in the Ledger Monthly Summary "Press Alt+N (Auto Column) and select Quarterly";
  the screen "displays the Closing Balance of both the quarters side-by-side"; "Set the Show Total
  Column to Yes if you want the total of Closing Balances to appear in the report". The engine
  lays out the period's own quarters, in order, as one column each holding the ledger's balance at
  the quarter's end, then a Total column, the sum of those balances as the page words it
  (`ledgerly_reports::ledger`, `build_quarterly_summary`; any other comparative list stays
  Unsupported). Alt+N on the summary lists None (the months) and Quarterly; F12 on the quarters
  sets Show Total Column (No to start), which shows or hides the engine's Total column; Enter on
  the row opens the ledger's vouchers over the whole period. Ours, because the page is silent:
  the one row, "Closing Balance" (the page names no other); the list's two choices (the page names
  no other); No as the option's start. A one-day period's quarter is that day, so it reads as the
  daily breakup (the same closing). Tests: `rp5_ledger::ledger_quarterly_summary_*`,
  `::a_comparative_list_that_is_not_the_periods_quarters_is_still_refused` (a guard: passed before
  and after), app `s41_tb_auto_column::quarterly_on_the_monthly_summary_*`,
  `::alt_n_on_the_summary_lists_none_and_quarterly_and_f12_opens_the_option`. Seen failing:
  `s57-seen-failing/reports-quarterly-highlow.txt`, `app-ledger-lines-knockout.txt`,
  `app-alt-n-list-knockout.txt`. A column headed by a period's range ("01-Apr-2026 to
  30-Jun-2026") keeps 220 px, and so do the figure columns beside it, when the table scrolls sideways (as the mock gives the quarter), so
  neither the heading nor a balance such as "1,93,500.00 Dr" is cut; the quarterly profit and loss,
  trial balance and balance sheet, headed the same way, gain the same room (`generic.rs`
  `figure_width`; test `s43_wide::columns_headed_by_a_period_keep_room_for_the_range`). The crumb
  stays "Monthly summary" (`::the_quarterly_summary_reads_as_the_mocks_crumb`). Both seen failing:
  `s57-seen-failing/app-range-width-and-crumb-knockout.txt` and, for the drawn span,
  `app-range-span-knockout.txt`. Changed input of an existing test:
  `rp5_ledger::comparative_filter_and_exceptions_are_unsupported` asked for `Comparative([April])`
  to be refused; over April that list is now April's one quarter, the quarterly summary, so the
  refused list is 1 to 15 April and a new assertion checks April alone lays out as the quarters.
- **FIXED (round s57)** the Daily Breakup's F12 Show Highest Balance & Lowest Balance (mocks
  `balance-sheet.ledger-daily-configure`, `.ledger-daily-highlow`). The Cash/Bank Book page (read
  2026-12-08), "Daily Breakup of Ledgers": "Press F12 (Configure) in the Daily Breakup of Ledger
  screen and set Show Highest Balance & Lowest Balance to Yes, to see the highest or lowest cash
  balance recorded in the month". The engine reads them from the breakup it answers
  (`ledgerly_reports::ledger::highest_and_lowest`), in the same background answer, so they never
  sit over other days (a new period brings its own; test
  `s41_tb_auto_column::the_highest_and_lowest_follow_a_new_period_and_never_show_over_another`,
  seen failing with the answer's pair not taken: `s57-seen-failing/app-extremes-follow-knockout.txt`).
  Ours, because the page is silent on the display and the ranking: two lines under the days,
  "Highest Balance" and "Lowest Balance", each with the balance and every day that closed on it
  (a tie names them all, never one picked); balances rank by signed value, a debit above a credit
  (the page shows a credit cash balance in red, as a negative one); the opening balance is not a
  day. Tests `rp5_ledger::the_daily_breakups_highest_and_lowest_balance_name_every_day_that_holds_them`,
  `::a_credit_balance_is_lower_than_any_debit_balance`,
  `::highest_and_lowest_are_refused_on_any_report_but_a_daily_breakup`, app
  `::the_daily_breakup_shows_the_highest_and_lowest_balance_when_set`.
- **DELIBERATE** Show Closing Balance (F12) on the Ledger Monthly Summary: the Cash/Bank Book page
  (read 2026-12-08) says to set it to Yes to see "what amount is left in your account at the end of
  a given period", and gives no start value. Our summary always shows each month's Closing
  Balance, which is what the option shows; an option that hid it would hide the figure the screen
  is for, and its start value would be a guess.
- **FIXED (round s111)** the Cash/Bank Book: Enter on a ledger opens its Ledger Monthly Summary (its
  vouchers when the period is not inside one financial year). Which ledgers it lists is settled by
  help.tallysolutions.com/docs/te9rel65/Creating_Masters/Accounts_Info/Intro_Groups.htm (read
  2026-12-25): "An account under Cash-in-hand group or Bank Accounts/Bank OCC A/c group is printed
  as a separate Cash Book in the traditional Cash Book format". Bank OCC A/c is that page's other
  name for Bank OD A/c, so overdrafts are listed, under their own group, and a note on the screen
  says so. NOT OBSERVED in the product: that the summary screen itself lists them. OURS: ledgers by
  name, the group sums and the total line. **NOT BUILT**: the F12 options that hide a column.
- **FIXED (round s56)** Ctrl+F6 (Daily), the Daily Breakup of Ledger (mock
  `balance-sheet.ledger-daily`). The Cash/Bank Book page
  (<https://help.tallysolutions.com/cash-bank-book-tally/>, read 2026-12-08), "Daily Breakup of
  Ledgers": select the Cash ledger, "drill down to the required month", then "Press Ctrl+F6
  (Daily) to view the Daily Breakup of the Ledger", which shows the balances of the selected
  month. Ctrl+F6 on a month of the Ledger Monthly Summary opens that month's breakup; on the
  ledger's vouchers (where a month's drill lands) it opens the breakup of their period. The engine
  computes it (`ledgerly_reports::ledger`, a comparative layout of exactly each day of the period,
  in order; any other comparative list stays Unsupported, since the rows are filled by a sweep in
  date order). Enter on a day opens that day's vouchers; a new period (F2) brings its own days.
  The page does not name the screen Ctrl+F6 is pressed on: taking it on both the summary's month
  and the ledger's vouchers is Ledgerly's choice. A second F2 is tested too
  (`the_daily_breakup_follows_a_new_period_twice`, seen failing with the day-follow code knocked
  out: `s56-seen-failing/app-daily-f2-twice-knockout.txt`).
  Tests: `rp5_ledger::daily_breakup_*`, `s41_tb_auto_column::{ctrl_f6_on_a_month_of_the_summary_opens_its_daily_breakup,
  ctrl_f6_on_a_ledgers_vouchers_opens_its_daily_breakup_and_f6_its_summary,
  the_daily_breakup_shows_each_day_of_the_month, enter_on_a_day_of_the_breakup_opens_that_days_vouchers}`
  (seen failing: `s56-seen-failing/reports-daily-*.txt`, `app-daily-*.txt`).
  **DELIBERATE** the page names no columns and no Enter on a day: the Debit, Credit and Closing
  Balance columns and Enter opening the day's vouchers are the summary's, carried over; every day
  of the period is a row, a quiet day too, so each day's balance shows.
- Built in s25 (app): the Cost Category Summary opens from the palette ("Cost Category Summary",
  mock `cost-centres.default`); Enter on a centre opens its break-up (`cost-centres.breakup`). On the
  voucher entry screen (payment, receipt, contra, journal), Enter on the amount of a ledger with cost
  centres applicable opens its cost centres (`payment.cost-centres`): a centre and its part per row,
  Enter on an empty centre accepts, Esc goes back to the amount. The parts are saved under the line;
  the engine refuses them on save when they do not add up.
- **FIXED (round s32)** the Ledger Break-up in the app (mock `cost-centres.ledger-breakup`): the
  palette has one "Ledger Break-up: name" row per ledger with cost centres applicable, A to Z, and
  each opens the engine's report in the report viewer (`tests/s32_ledger_breakup.rs`).
  **DELIBERATE** the product asks for the ledger after Ledger Break-up is chosen; the palette is
  the app's picker, as it is for each bank's reconciliation.
- **FIXED (round s47)** the item invoice opens cost centres: when the sales or purchase ledger has
  cost centres applicable, Enter at the end of a stock line opens Cost centres for that line's
  value (mock `sales-invoice.cost-centres`), with the voucher entry popup's rules (a centre and its
  part per row, the first part offered the line and each next one what is left, Enter on an empty
  centre accepts, at least one part, Esc back to the line). The item invoice's Cost Centre
  Allocations are made for each item after its sales ledger
  (help.tallysolutions.com/tally-prime/sales-process/salesperson-details-collection-commission-tally/,
  read 2026-12-07). The parts are kept with the line (`LineRefs::cost`, checked like a ledger
  line's: each category adds up to the item line), and the sales line the invoice posts takes the
  parts of all its lines, centre by centre (`ledgerly-api` `item_ledger_cost`, for GST and
  no-GST invoices), so the cost centre reports read them. Item lines on one ledger that are
  allocated in a category and others that are not are refused by name (the posted line cannot
  carry part of itself); the screen never makes such an invoice, since every line on a ledger
  that takes cost centres is allocated. An alteration opens the parts as typed. Tests:
  `ledgerly-model/tests/s25_cost_allocations.rs` (item lines), `ledgerly-api/tests/s47_item_cost.rs`,
  `ledgerly-app/tests/u5_item_invoice.rs` (cost centres).
- **FIXED (round s49)** the item invoice's popup has the Cost category box: with more than one
  category it opens on the box, typed and picked from the categories matching what is typed, then
  the centres of the category chosen (help.tallysolutions.com/allocate-payments-to-cost-centre/,
  "Record Transactions Using Cost Category for Parallel Allocation", read 2026-12-06), as the
  voucher entry popup since round s34; Shift+Enter from a part's centre goes back to the box for
  that part, so a line is allocated in parallel, each category's parts adding up to the line (the
  first part of a category is offered the whole line). A saved line opens for alteration with each
  part's category (before, a part outside the first category was refused). Mock
  `sales-invoice.cost-category-pick`; `ledgerly-app/tests/u5_item_invoice.rs` (round s49 section).
- **FIXED (round s49)** the particulars of an accounting invoice and of an invoice as voucher take
  cost centres: Enter on the amount of a particular whose ledger has cost centres applicable opens
  Cost centres for that ledger, the same popup as an item line's (Cost category box with more than
  one category, at least one part, the first part offered the line), as the cost allocation opens
  on accepting the amount (help.tallysolutions.com/tally-prime/financial-controlling/cost-centre-or-profit-centre-tally/,
  read 2026-11-29). The engine posts the parts on the particular's line, with GST and without
  (`ledgerly-api` `account_cost`), and an alteration opens them as saved (before, such an invoice
  was refused for alteration). Mock `sales-invoice.as-voucher-cost-centres`;
  `ledgerly-app/tests/s49_particular_cost.rs`, `ledgerly-api/tests/s49_particular_cost.rs`.

### Multiple currencies (round s26, engine, API, CLI and app)

- Built in s26: currency masters, rates of exchange by date (standard, selling, buying), ledgers
  kept in a currency with an opening in it, and vouchers carrying a foreign amount and rate per
  line, bill or item; a bill opened in a currency settles by its foreign amount, and what is left
  in rupees is the realised gain or loss (help.tallysolutions.com/create-alter-or-delete-currencies/,
  /set-up-forex-rates/ and /tally-prime/accounting/currency-in-tallyprime-faq/, read 2026-11-30).
- Built in s26: the Unadjusted Forex Gain/Loss statement (all ledgers, or one), a ledger's vouchers
  with their foreign amounts and rates, and the receivables or payables in a foreign currency
  (`ledgerly-reports/src/forex.rs`); the Balance Sheet line "Unadjusted Forex Gain/Loss"
  (help.tallysolutions.com/account-for-forex-gain-or-loss/, read 2026-11-30); and the adjustment
  journal that moves the gain or loss to the forex ledger. CLI: `ledgerly export forex FILE
  --as-of DATE [--ledger NAME [--vouchers [--from DATE]] | --receivables | --payables] --out PATH`
  and `ledgerly forex-adjust FILE --as-of DATE --forex-ledger NAME`.
- Built in s26, in the app: the Currencies screen (Ctrl+K, Currencies; mock `currencies.*`)
  lists the currencies with their latest Standard Rate and the ledgers kept in a currency, and
  creates a currency (Alt+C, the nine fields of create-alter-or-delete-currencies, all required:
  the page gives no defaults), enters the rates of exchange for a date (Ctrl+Enter) and keeps a
  ledger in a currency with its opening typed as `$100 @ 80` (Alt+L). A voucher line takes an
  amount in a currency as `$500 @ 82` (mock `contra.forex`), worth amount x rate to the nearest
  paisa; each bill of the line takes the line's amount, or its own typed `$` amount when the line
  has several. The Unadjusted Forex Gain/Loss statement is on the report menu (mock
  `forex.default`). The company setup row "Multiple currencies" has no switch: the help pages name
  none, and currencies are always on.
- **DELIBERATE** the rate of exchange on a voucher is always typed, so `$500` without `@ rate`
  is refused. The older Defining Rates of Exchange page
  (help.tallysolutions.com/docs/te9rel64/Advanced_Features/Advanced_Accounting_Features/Defining_Rates_of_Exchange.htm,
  read 2026-11-30) does say the rate is "defaulted automatically" (the selling rate on receipts,
  the buying rate on payments), but create-purchase-voucher-with-foreign-currency (read the same
  day) puts the Last Voucher Rate ahead of the Specified Rate when both exist, and no page says
  which voucher's rate that is (see the Last Voucher Rate below). Whenever a voucher exists in the
  currency, a filled-in rate would be a guess, and a voucher valued at it a wrong number.
- Built in s26, in the app: the Ledger Forex Gain/Loss Statement of one ledger, a ledger's
  vouchers with their forex details, the receivables and payables in a foreign currency (mock
  `forex.*`), the adjustment journal (Alt+J), and altering or deleting a currency (Enter, then
  Alt+D; a currency in use is refused with the engine's reason).
- Built in s26: an item invoice priced in a foreign currency (`$10 @ 82` in the rate cell, the
  form of help.tallysolutions.com/create-sales-voucher-with-foreign-currency-and-print-invoice-in-tallyprime/,
  read 2026-11-30); the party's line owes the items' foreign total at that rate, in one bill or in
  several typed in the currency (below).
  An invoice that adds rupee tax or a round-off to dollar lines is refused: no page says what the
  party owes in the currency then.
- Built in s26: a ledger's opening balance in a currency must be at the master's rate of exchange
  on the day before the books begin (the currency FAQ, read 2026-11-30: the rate "as on the date
  previous to the Books beginning from date" should be the opening's rate); and the rates of a date
  are removed by entering every rate of that date blank (the FAQ's (e)).
- Built in s26: opening bills of a bill-wise party ledger, each in a foreign currency at its own
  rate or in rupees (the FAQ's Q2: the opening balance broken "into multiple bills" with the rate
  of exchange, "at different Foreign Exchange Rates"). Saving them sets the ledger's opening
  balance to their total; they are pending in Outstanding and the receivables in a foreign
  currency, and settle bill by bill with the forex gain or loss kept. In the app: Alt+B on the
  Currencies screen (mock `currencies.bills`), one bill a line. Each bill is dated before the
  books begin; the FAQ speaks only of the opening balance. No page read gives the opening bill's
  fields (help.tallysolutions.com/tally-prime/accounting/bill-wise-details/ and
  /bill-wise-details-tallyprime/ answer 404, read 2026-11-30), so a bill is name, date, amount and
  side, with no credit period.
- Built in s26: "Show Base & Foreign Currency for Total" on an invoice print
  (help.tallysolutions.com/create-and-print-a-sales-invoice-with-foreign-currency/, read
  2026-11-30: "The Total Invoice Amount appears in both the base currency and the foreign
  currency"). The party's foreign amount prints under the grand total, after the engine has
  checked its rupee value against the total. In the app the switch is in the print card of an
  invoice whose party owes a foreign amount, whether printed from the entry screen or from a
  report's voucher (the Day Book's drill; mock `sales-invoice.print-forex`), off at first;
  `PrintSetup::base_and_foreign_total` in the API. For it, an invoice that charges no tax (an
  export under LUT or bond) now prints: its taxable value is its items', its GST rate 0%, and a
  party outside India prints "Outside India" for its GSTIN and, when the voucher has none, for the
  place of supply (IGST Act s.11(a)).
- Built in s26: a Journal of a voucher class with "Class for Forex Gain/Loss Adjustments". The
  help's account-for-forex-gain-or-loss (help.tallysolutions.com/account-for-forex-gain-or-loss/,
  read 2026-11-30) alters the Journal voucher type with a class name, the class set to Yes and the
  forex ledger (under Indirect Expenses or Indirect Income); in a Journal of the class the ledgers
  with a forex gain or loss are shown and selected. The Currencies screen makes the class (Alt+V;
  mock `currencies.voucher-class`), as voucher types had no screen of their own then (Masters has
  one since round s35, without the class); F7 on a Journal type with the class asks for it (mock
  `journal.forex-class-pick`) and lists each ledger with its gain or loss on the voucher date;
  Space selects a ledger and Ctrl+A posts the journal for the selected ledgers only (mock
  `journal.forex-class`). The class is kept beside the voucher type (`SetVoucherClasses`), so
  voucher types saved before keep their bytes. Alt+J and `ledgerly forex-adjust` still post the
  adjustment for every ledger.
- **DELIBERATE** the amounts in a Journal of the forex class are the engine's and cannot be typed.
  The older Voucher Class for Journals page
  (help.tallysolutions.com/docs/te9rel54/Creating_Masters/Accounts_Info/Voucher_Class_for_Journals.htm,
  read 2026-11-30) says the amounts are calculated automatically; account-for-forex-gain-or-loss
  has the user "enter the amount". The risk of accepting a typed amount that differs from the
  calculated one, exactly: neither page says which of the ledger's bills (or its on-account part)
  a partial amount adjusts, so the ledger's unadjusted gain or loss, its bills' values and the
  Balance Sheet line after it would be guessed numbers.
- **DELIBERATE** the Last Voucher Rate is not shown beside the Selling and Buying rates and does
  not fill in a voucher's rate. The risk, exactly: the rate shown or used would be the wrong
  voucher's whenever two vouchers in the currency differ in date order and entry order, or when a
  voucher type other than the one the product counts (a journal or contra rather than a sale,
  purchase, receipt or payment) was the last. Pages read 2026-11-30: set-up-forex-rates shows it
  "for reference" for currencies used in transactions; create-purchase-voucher-with-foreign-currency
  uses it before the Specified Rate; the Defining Rates of Exchange page (te9rel64) calls it the
  rate "at which the currency was last used"; the currency FAQ orders the Forex Rate as Standard
  Rate, buying voucher rate, buying specified rate, selling voucher rate, selling specified rate.
  None says whether "last" is by date or by entry, nor which voucher types give the buying and the
  selling voucher rate. The report engine's Forex Rate refuses for the same reason (below).
- **NOT BUILT** a cost centre part's own amount in a foreign currency: a part typed as `$50 @ 80`
  is kept as its rupee value (4,000.00), a part of the line's rupee amount, and no foreign amount
  is kept for it. No page read gives a cost centre part a foreign amount (all read 2026-11-30):
  help.tallysolutions.com/currency-in-tallyprime-faq/, /cost-centres-in-tallyprime-faq/,
  /tally-prime/financial-controlling/cost-centre-or-profit-centre-tally/,
  /tally/cost-centre-allocation-tally/ and /allocate-payments-to-cost-centre/ say nothing of a
  foreign currency; /cost-centre-allocation/ and /cost-centres-and-cost-categories/ answer 404.
  Read again 2026-12-25: the currency FAQ and /cost-centre-allocation-tally/ still say nothing of
  it.
- Built in s26: several bill references on an item invoice priced in a foreign currency. The
  currency FAQ (help.tallysolutions.com/currency-in-tallyprime-faq/, read 2026-11-30) settles a
  party's bills one by one, each with its own amount typed "in the foreign currency", and does not
  allow bills to be set off together when their separately rounded rupee values do not add up. So
  each bill's amount is typed as `$60 @ 82` in More details (Ctrl+I; mock
  `sales-invoice.forex-bills`), at the invoice's currency and rate; one left blank takes the rest.
  The foreign amounts must make the invoice's and the rupee values its value, or the invoice is
  refused with the reason (the FAQ's case); a bill typed in rupees among several is refused, since
  no page gives its foreign amount.
- **DELIBERATE** the Forex Gain/Loss column is the entry the adjustment journal makes on the forex
  ledger: Dr is a loss, Cr a gain. The FAQ calls its realised purchase paid at a higher rate a
  loss but its unrealised purchase valued at a higher rate a gain of 500, though both raise what is
  owed; both are shown Dr here, so the column and the journal never disagree.
- **DELIBERATE** the Forex Rate follows the FAQ's order (Standard Rate on the date, buying voucher
  rate, buying specified rate, selling voucher rate, selling specified rate), but neither page says
  which voucher gives a "voucher rate" or whether an earlier date's rate carries forward. So without
  that day's Standard Rate the specified rates are used only when no voucher in the currency is
  dated on or before the day, and otherwise the report is `Unsupported` and asks for the Standard
  Rate.
- **DELIBERATE** the Balance Sheet line sits with the differences, on the side its sign puts it;
  account-for-forex-gain-or-loss says only that the difference "appear[s] as Unadjusted Forex
  Gain/Loss in the Balance Sheet". A sheet with forex and a scenario other than Actual is
  `Unsupported`.
- **DELIBERATE** gain or loss is ledger-wise only; the FAQ says it is not tracked item-wise.
- Built in s111: a rupee value typed after the rate (`$1205.68 @ 74.16 = 89413.22`), for the
  currency FAQ's own case (its fourth solution, read 2026-12-25): a line that settles two or more
  bills at its rate and is worth what they are worth, each rounded by itself. **REFUSED** any other
  value: no page says what it would mean.
- Built in s111: the Trial Balance, Balance Sheet and Profit & Loss A/c in a foreign currency at a
  rate the user types ("If the exchange rate isn't specified, you can enter it here", "You can also
  observe the exchange rate in the report",
  help.tallysolutions.com/view-reports-with-foreign-currency/, read 2026-12-25). **DELIBERATE** each
  figure is converted by itself to the currency's decimal places, so a total can differ from its
  rows, and the report says so; no rate is filled in from the currency's list. **NOT BUILT** other
  reports in a foreign currency, one column for each currency, and keeping the currency when a row
  is opened.
- **NOT BUILT** currencies in the XML import and the live pull: no help page read gives the XML
  layout of a currency master, a ledger's currency or an amount in a foreign currency
  (help.tallysolutions.com/sample-xml/ and the currency FAQ, read 2026-11-30). A `<CURRENCY>`
  master in an import file is listed as not read, by name; a foreign amount that is not a plain
  rupee amount is refused by the amount reader, so nothing is imported as a wrong rupee figure.
  Read again 2026-12-25: /sample-xml/ says only that non-base currencies must be "available" before
  an import, and /import-data-from-xml-or-json/ gives entity codes for two symbols;
  /understanding-tally-xml-tags/, /what-are-the-changes-in-xml-tags/, /xml-integration/, the two
  /xml-requests-and-responses/ pages and /tally-prime-integration-using-json-1/ show no currency
  master or foreign amount.
- Built in s111: amounts on account in the foreign-currency outstandings, a row for each currency
  they were entered in, not converted and not set against a bill; the party's Pending is then its
  ledger's balance. **DELIBERATE** the layout: no page shows one.

## Sales invoice and item invoices (`sales-invoice.*`)

- **DELIBERATE** a company without inventory gets an accounting invoice
  (help.tallysolutions.com/sales-of-goods-services/ and
  help.tallysolutions.com/tally-prime/sales-process/faq-sales/, both read 2026-11-23).
- Built in s27: a company without GST (`sales-invoice.no-gst`, `purchase.no-gst`). The sales page
  asks the party, the sales ledger and the stock items with quantity and rate, and GST and its place
  of supply belong to a company with GST enabled (F11)
  (help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/, read 2026-11-30). So
  such a company's sale, purchase and note heads draw no Place of supply, Party GSTIN or e-Invoice
  box, and no GSTIN next to the party. The lines have no HSN or GST column, the particulars no GST
  rate, and the tax box shows only the engine's invoice total (`Api::plain_invoice`, with each line's
  value). No e-invoice check is asked.
- Built in s27: As voucher on a company without GST (`sales-invoice.no-gst-as-voucher`). The party
  goes on line 1 (Dr on a sale, Cr on a purchase) and the ledgers with their amounts follow, as the
  sales page says. With no GST there is no tax ledger to fill, so `Api::plain_invoice` gives the
  party the sum of the typed lines, and each ledger keeps its own amount. The entry is stored as an
  accounting invoice, as the GST path stores it. The subtitle drops its GST clause. A line with no
  amount is refused, even on a GST ledger left from before GST was turned off: only a GST
  company's engine fills those. The API also refuses a zero particular, whoever sends it.
- **DELIBERATE** Ctrl+H opens a list of the modes and a pick changes the mode, as the sales and
  purchase pages say ("Press Ctrl+H (Change Mode) > select" a mode; Item Invoice, Accounting Invoice,
  As Voucher in that order; help.tallysolutions.com/sales-of-goods-services/ and
  help.tallysolutions.com/tally-prime/purchase-process/purchase-goods-and-services-tally/, read
  2026-11-26). The pages do not describe the list, so its look is ours (`sales-invoice.mode-list`):
  a card under the mode button, opening on the current mode, Up and Down, Enter or a click. A note
  is offered Item and Accounting only (the engine taxes an as-voucher entry for sales and purchase
  invoices). Accounting and as voucher share their ledger lines.
- **DELIBERATE** in As voucher the party is typed on line 1 of the table, the Dr line of a sale (the Cr
  line of a purchase), as the page says ("In the Dr field, select the party ledger",
  help.tallysolutions.com/sales-of-goods-services/, read 2026-11-26); the head has no Party box. The line
  takes the party list, Alt+C creates a ledger there, Ctrl+D on it empties the party (the engine needs one,
  so the line cannot be removed) and a mode switch keeps the party. The Enter order stays Party, Place of
  supply, Reference, then the ledger lines: the engine needs the place before it can name the GST heads,
  and the product asks it on the Party Details step that follows the party (gst-sales-tally page, read
  2026-11-26). A purchase in As voucher loses the supplier's GSTIN badge the head showed (it sat next to
  the Supplier box); Party GSTIN still shows on a sale.
- **DELIBERATE** As voucher shows Dr and Cr, not By and To (the pages offer both). Its table lists the
  party (Dr), each typed ledger, and the engine's invoice round-off line when there is one, as the
  mock's `sales-invoice.as-voucher` does. Every figure of the party, a GST ledger and the round-off
  is the engine's, in Indian grouping, and empty until the engine has answered. A typed amount
  keeps its right edge a little left of the engine's figures (it is an input).
- **DELIBERATE** the pages say nothing on the GST ledger lines of an as-voucher entry, so the rule is
  our choice, built on the GST sales and GST-not-calculated pages (read 2026-11-26): the user picks the
  GST ledgers, they must be exactly the heads of the supply (CGST and SGST, CGST and UTGST, or IGST),
  an amount typed on one is replaced, and the engine fills the party line. A stock item line, a
  cess ledger, no GST ledger or the wrong heads show "Not supported yet" with the reason.
- **DELIBERATE** an as-voucher entry is saved as an accounting invoice (the GST returns read that
  mode); it opens again as one.
- **DELIBERATE** the e-Invoice cell shows the API's answer: "JSON ready (INV-01)" only when the invoice
  mapped to the schema and passed the local check, "Not ready" with the API's reason (the mock's
  `sales-invoice.einvoice-not-ready`), "Not applicable: B2C" for an unregistered buyer, a dash until the
  engine has answered. Source: NIC schema page (einv-apisandbox.nic.in/version1.03/generate-irn.html,
  read 2026-11-26). The sample company and its registered parties have two-line addresses and PIN
  codes (synthetic street lines, PINs in each city's India Post range), so the default invoice says
  "JSON ready (INV-01)" as the mock does; the printed paper and the mock's paper both carry the street,
  city, state and PIN. The mock's not-ready state is a buyer with no PIN: the capture removes Shree
  Ganesh Traders' PIN from a copy of the sample (`Fixture::GodavariBuyerNoPin`), and the reason is the
  API's: "the buyer Shree Ganesh Traders has no PIN code (Pin is required)".
- **FIXED (round s32)** as voucher, the head is the date, the voucher's Reference no., the place of
  supply and the party's GSTIN, as the mock's `sales-invoice.as-voucher` draws it, with no e-Invoice
  cell. The reference is the product's voucher "Reference No.": "How can I add Reference No. during
  voucher entry?" (help.tallysolutions.com/tally-prime/accounting/accounting-faq/, read 2026-12-06)
  answers F12 "Provide Supplier Inv/Ref No. and Date" for all vouchers, or Ctrl+I for one; the
  sales page (help.tallysolutions.com/sales-of-goods-services/, read 2026-12-06) names no other
  head field as voucher. Enter goes from the place to the reference, then to the first ledger line
  (`ledgerly-app/tests/s16_as_voucher_screen.rs`, `s17_party_line.rs`).
- **DELIBERATE** the Reference no. is always shown as voucher: the FAQ does not say whether the F12
  option is on by default, and Ledgerly has no per-voucher-type F12 options yet; an empty field
  saves nothing.
  The accounting invoice keeps both cells, as the mock's accounting states do; there the e-Invoice
  cell gives the API's true answer ("an accounting invoice has no items to list").
- **DELIBERATE** the mock's "upload: v1.1" note is shown only beside "JSON ready"; upload itself has no
  network and is the user's step on the IRP bulk-upload page (help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/,
  read 2026-11-26). A credit note maps as CRN, naming the invoice its reference points to in
  RefDtls.PrecDocDtls (s23). A debit note to a supplier is refused: in these books it is the purchase-side document
  (the party is the supplier); a debit note raised on a customer maps as DBN (round s107, below).
  Accounting invoices, reverse charge, UTGST and cess invoices are `Unsupported` with the reason.
  Round s32 audit: the upload is the user's step on the IRP page: Ledgerly makes no network call for
  it (local first), and says so beside the file.
- **DELIBERATE** Ctrl+E on a saved sales invoice's voucher view exports its e-invoice JSON to a chosen
  file and says where in a note (the mock's `balance-sheet.voucher-einvoice-exported`); the key bar keeps
  the mock's generic "Ctrl+E Export". The export is covered by headless tests
  (`tests/s18_einvoice_export.rs`, and the sample's SI/0405 in `ledgerly-sample/tests/s18_einvoice_pins.rs`).
- **FIXED (round s51)** the voucher view's Ctrl+E wrote the single invoice object, while the IRP's
  bulk upload page takes the NIC's bulk layout, a JSON array (`EINVOICE_SCHEMA.xlsx`, "Sample
  JSON"); the e-Invoice list's export already wrote the array. The file is now a one-element array,
  the same layout (`ledgerly-app/tests/s18_einvoice_export.rs`). The command line's export
  (`ledgerly-cli`) still writes the object, for the API.
- **FIXED (round s48)** export from a list: the e-Invoice screen marks invoices pending generation
  with Space and Ctrl+E exports the marked ones (all pending when none is marked) to a typed folder,
  Ctrl+A writes; the product lists the transactions "pending for generation", the user selects
  some, Offline Export shows how many and saves the JSON files to a chosen folder
  (help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/, read 2026-12-07). An invoice not
  pending (missing information, with an IRN, mismatched, cancelled) is left out with its reason and
  the rest are written; a file already in the folder is kept (`ledgerly-api/tests/s48_einvoice_bulk_export.rs`,
  `ledgerly-app/tests/s48_einvoice_export_screen.rs`, mock `einvoice.export`, `einvoice.exported`).
- **FIXED (round s50)** several invoices in one file: the export writes the invoices pending
  generation into one JSON array file, each element the single export's object; the NIC's
  `EINVOICE_SCHEMA.xlsx` (files from einvoice1.gst.gov.in/Documents/, read 2026-12-07 as data),
  sheet "Sample JSON", wraps the invoice object in a JSON array (`[{ "Version":"1.1", ... }]`),
  and the bulk tool manual (`UserManual_BulkE_invoiceGenerationtool.pdf` v1.01, p. 15) says the
  prepared file holds "details of the multiple invoices" (`ledgerly-api/tests/s48_einvoice_bulk_export.rs`,
  `ledgerly-app/tests/s48_einvoice_export_screen.rs`, mock `einvoice.export`, `einvoice.exported`).
  The s48 per-invoice files (`SI_0002.json`) are gone; those tests' assertions changed with it.
- **DELIBERATE** a file holds at most 1,000,000 bytes and the next invoices go into a new one; an
  invoice over that alone is not written, with the reason. The product splits "under 2 MB"
  (help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/, read 2026-12-07) and the manual
  allows 2 MB (pp. 15, 19), but the IRP's page says a file "should not exceed 1MB"
  (einvoice6.gst.gov.in/content/kb/bulk-generation-cancellation/, read 2026-12-07); 1,000,000
  bytes meets every reading. The file names are Ledgerly's own: `e-invoices-` or `irn-cancel-`,
  the export's time (`YYYYMMDD-HHMMSS`, India time) and the file's number; when one is already in
  the folder, nothing of the export is written.
- **FIXED (round s50)** the bulk cancellation file: Space also marks an invoice with an IRN (IRN
  Generated, or a mismatch with its QR code), Ctrl+E lines the marked ones up for cancellation
  beside the invoices pending generation, as the product's Send for e-Invoicing lists the
  transactions "pending for generation and cancellation" and Offline Export counts both (same page;
  help.tallysolutions.com/cancel-irn-e-invoice-offline-tallyhelp/, read 2026-12-07: the file goes to
  e-Invoice > Bulk IRN Cancel). The card asks the reason and a remark. The file is the NIC's
  `EINVOICE_CANCEL_SCHEMA.xlsx`, sheet "Schema" ("E-Invoice Bulk Cancel Schema"):
  `{"Version", "Canceldtls":[{"Irn","CnlRsn","CnlRem"}]}`; `CnlRem` is optional (sheet "E-Invoice
  Attributes", 0..1) and left out when empty; the reasons are 1 Duplicate and 2 Data Entry Mistake
  only (sheet "Master Codes"; "Validations" 4), so 3 and 4 are refused for this file. An IRN past
  24 hours or with an active e-way bill ("Validations" 1 and 3) is left out with the reason.
  Writing the file records nothing: the cancellation is recorded on the voucher (Alt+Q) once the
  IRP has done it (`ledgerly-api/tests/s50_irn_bulk_cancel.rs`,
  `ledgerly-app/tests/s50_einvoice_cancel_export.rs`, mock `einvoice.export-cancel`,
  `einvoice.exported-cancel`). The workbook's "Sample JSON" sheet shows one bare request without
  `Version` or `Canceldtls`: that is the single request, not the bulk file.
- **DELIBERATE** the bulk cancel file's `Version` is `"1.01"`, the Attributes sheet's sample data:
  the only value the NIC gives, not a rule it states (the Schema sheet's minLength 4 also rules out
  the generation file's `"1.1"`). Which rows Space marks for cancellation is Ledgerly's own: the
  product's pending-cancellation list comes from vouchers cancelled in it, which these books keep
  as recorded events instead; with nothing marked, Ctrl+E never lines up a cancellation.
- **BUILT** (round s111) the export for IRN generation is recorded (`EDocEvent::IrnExported`) and
  the invoice is listed under Exported until its IRN is recorded; it is written again when marked,
  and a failed export records nothing. **DELIBERATE** an invoice whose e-invoice JSON changed since
  is Pending again, with the export named: the e-Invoice report page and the offline page
  (<https://help.tallysolutions.com/how-to-view-e-invoice-report-and-get-irn-information-tallyhelp/>,
  <https://help.tallysolutions.com/generate-e-invoice-offline-tallyhelp/>, read 2026-12-25) do not
  say when an altered voucher leaves Exported. **NOT BUILT** "For IRN Cancellation" under Exported:
  a cancellation export is not recorded.
- **DELIBERATE** the sample GSTIN is synthetic and the rule pack reads "2026.1-slabs".
- **DELIBERATE (round s32, was FIX)** the save toast has no Undo Ctrl+Z: the product keeps no undo
  of a saved voucher. It opens the previously saved one with Page Up, cancels it with Alt+X and
  deletes it with Alt+D (help.tallysolutions.com/keyboard-shortcuts-tally-prime/, read 2026-12-01
  and 2026-12-05; the Day Book page says a cancelled voucher's "number gets retained"). The mock's
  toast (index.html, `toast()`) and the app's save notice (`shell/voucher_note.rs`,
  `ledgerly-api/src/save_feedback.rs`) offer Open (Page Up), Cancel and Delete as the engine allows
  them; an Undo would be a key the product does not have.
- **DELIBERATE** the empty tax box shows dashes, not 0.00, until the engine has answered (never a
  wrong number); the rate shows as typed because rate parsing stays strict.
- **DELIBERATE** the party list offers every ledger, recents first: the page
  (help.tallysolutions.com/tally-prime/gst-regular-sales/gst-sales-tally/, read 2026-11-26) says a party
  is a Sundry Debtor or Creditor ledger and that a Cash or Bank ledger can be picked too, and gives no
  other rule, so the list is not narrowed.
- **DELIBERATE** a sale's place of supply is filled with the party's state and can be typed over (round s30:
  a party ledger has a "Place of Supply (for Outwards)",
  help.tallysolutions.com/india-gst-creating-party-ledgers-for-gst-tally/, read 2026-12-05). On a purchase the
  user chooses it ("Choose the Place of Supply", help.tallysolutions.com/gst-purchases-tally/).
  Since round s110 a typed place belongs to the party it was typed for: choosing another party of a
  sale, credit note or customer's debit note fills it again, and a filled one follows the date. A
  purchase keeps it.
- **DELIBERATE** while a line is invalid Save is disabled and the error is a red box with an alert
  icon naming the line. The valid lines keep the engine's amount and rate (the engine is asked about
  them alone); the tax box shows dashes, not figures for the half-entered invoice (never a wrong number).
- **DELIBERATE** a typed name that is no item stays typed in its row, and Enter or Alt+C opens the stock
  item's form with that name (round s30, below): no page read documents a free-text item on a voucher line.
  So the quantity and rate of
  that row cannot be typed, and the mock's `sales-invoice.validation-error` row 3 now shows the name alone
  (was "Drip kit deluxe", 4, 2,200.00: unreachable). The app lists both reasons (2 things to fix) as the
  mock does. Left over: the refusal's amber note stays under the red box, the Save button is disabled while
  a line is wrong, and the tax box shows dashes where the mock shows the valid line's partial total.
- **DELIBERATE** the unknown-item error ends "create it in Masters"; since round s30 Alt+C on the line
  creates it too.
- **DELIBERATE** the period-locked banner reads "lock date"; the date and Sales ledger are bare
  inputs; Disc % and Typed amount hide by default; there is no Discard button (Esc asks).
- **DELIBERATE** the focus ring is 2 points outside in the accent (index.html:65); hc widens it.

## Review queue, AI and privacy, Ask, quick entry, bill photo

- **BUILT** (round s112) `ai.purchase-bill.bill-ready`, `.bill-items`, `.bill-mismatch`,
  `.bill-duplicate`, `.bill-new-supplier` and `.read-before` (mock first): the bill as the purchase
  form's entry, with the questions the bill leaves open, the item rows, and each printed figure
  beside the engine's. Looked at in English and Hindi, 1366 and 800 points wide, light and dark.
- **DELIBERATE** (round s112) a printed figure is never adjusted to. A bill whose total is not rounded
  as the company's rounding rounds it, or whose tax is rounded another way, is stopped with both
  figures; the purchase form is the way on.
- **DELIBERATE** (round s112) a page of a PDF is shown as its words where they stand, on plain paper;
  its lines and pictures are not drawn, and the screen says so. A photo is drawn from a copy of at
  most 2048 pixels a side.
- **DELIBERATE** (round s112) in a narrow window the photo is 150 points wide and the boxes
  on it have no names; the box of the value being confirmed still stands out.
- **GAP** (round s112) refused, with the reason, and finished in the purchase form or not at all: an
  SEZ, overseas or UIN supplier; a supplier whose State is not its GSTIN's; a quantity in another
  unit than the item's; items kept by godown or batch; TCS on items; a bill with GST in a company
  without GST; TDS on a ledger-only bill in a company without GST; several active purchase voucher
  types.
- **GAP** (round s112) the file is not kept with the voucher: no store for one exists. The screen says so.
- **BUILT** (round s112) `ai.purchase-bill.needs-review`: beside each value read from a picture that
  waits for Confirm stands its own place on the picture, enlarged, cut out at the picture's full size.
  A value of a PDF shows its words on the page the same way.
- **DELIBERATE** (round s112) a bill of which little was read asks for no Confirm first: Enter opens the
  purchase form with what was read. The screen says that Hindi is not read from pictures.
- **BUILT** (round s112) a PDF with words of its own is read with no OCR model installed, and the log
  says "no model ran". One with a page that is a picture is refused whole, the page named, until the
  models are there: the other pages alone would pass for the bill.
- **BUILT** (round s112) the values of a PDF's own words can be confirmed together, once each was in
  sight beside its place on the page. The supplier, the bill's number, its date and the place of
  supply are confirmed one by one, and so is every value read from a picture.
- **GAP** (round s112) the engine's and the reader's own reasons are English on the Hindi screen, as
  everywhere.
- **BUILT** (round s112) one release constant per feature (`release.rs`); with bill reading alone the
  palette, the sidebar, the home page and AI and privacy name no other feature.
- **LATER (AI)** with AI out of the release (1.0.x) the queue lists bank matches and Rule D-02
  duplicates only; the sidebar count stays withheld. The later-release queue (`ai.review.default`,
  round s21, `release::set_ai_enabled(true)`) lists stored assistant drafts first, with Y accepting
  through the engine and N storing the rejection in the AI activity log; new-ledger suggestions and
  2B explanations are still not listed (no assistant produces them yet).
- **LATER (AI)** `ai.review.default`: the Rupa Polymers draft shows Amount "none" where the mock shows
  80,240.00. The engine blocks it: Rupa Polymers is bill-wise and the draft carries no bill
  reference ("the assistant does not propose bill references"). Settled with the bill photo round
  (a New Ref named by the supplier bill number, as the voucher form offers), not by the queue.
  Round s112 built that New Ref; the draft is still blocked in the queue until its place of supply
  is given, which is asked on the bill's own screen.
- **LATER (AI)** `ai.review.default`: Enter on a draft row says the draft's own screen is not built
  yet. Plain-words entry (round C) takes a new sentence, not a stored draft, so it is not opened
  from the queue; the bill photo screen is round D.
- **LATER (AI)** `ai.review.default`: the title bar's AI chip reads "AI: not set up" (the fixture
  company stores no tier); the mock's reads "AI on this computer" (AI settings round).
- **LATER (AI)** Home rows do not open their proposal; the empty state's "Read a bill" (Ctrl+Alt+O).
- **DELIBERATE** no optional-voucher list (help page "Display Optional Vouchers",
  help.tallysolutions.com/docs/te9rel66/Reports/MIS_Reports/Display_Optional_Vouchers.htm).
  Since round s110 a voucher is marked Optional with Ctrl+L on its entry screen and is listed in
  the Day Book, out of its total; Ctrl+L on its view opens it to be made regular.
- **DELIBERATE** the mock's `ai-settings.local` and `ai-settings.cloud` states are removed for 1.0.0;
  the screen is `ai-settings.off` only, with the two cards disabled. Their layout returns with the AI.
- **LATER (AI)** (1.0.x) the cloud panel, the local model rows, per-feature switches and AI event
  rows are later-release only. With AI on (round s21 B, `ai.ai-settings.local`, `.cloud`,
  `s21-b-sheet-1.png`): the Model file row (Ctrl+O chooses a file; only its path and size are
  read), the provider rows from the company's audited settings with the key state read from the
  key vault (the OS keychain in the real window), clickable per-feature switches stored as
  settings, and the log's When/Feature/Input/Output/Your decision rows from `AiActivityRecorded`.
- **LATER (AI)** `ai.ai-settings.local`: the log holds the fixture's one draft where the mock shows
  five rows (one per feature); the others appear as rounds C-F record them. The Output column says
  "Draft purchase" without the mock's line count, and the Input column shows "(hash 9f3c…)" where
  the mock says "(image hash 9f3c…e1)".
- **FIXED** (round s45 check: built, found in the code; was labelled FIX) (s21, `s21-k-sheet-1.png`) `ai.ai-settings.cloud-edit`: Ctrl+Enter on the cloud panel
  opens the provider/key form (mock state added first): request format, endpoint or base URL, a
  model per feature, and a masked key field that is never filled back from the vault. Ctrl+A saves
  (the provider as audited settings, the key to the vault only), Alt+D deletes the key, Esc closes
  the form. Keys as TallyPrime documents them (Ctrl+Enter "To alter a master", Ctrl+A "To accept
  or save a screen", Alt+D delete, Esc back; help.tallysolutions.com/keyboard-shortcuts-tally-prime/,
  read 2026-11-27). The API refuses a non-https endpoint, a format other than the two it speaks
  and an empty key; tests and captures use `MemoryVault` only, and nothing opens a connection.
- **DELIBERATE** (owner, 2026-11-27) the cloud provider is the Anthropic Messages API with the
  user's own key or an OpenAI-compatible chat endpoint given as a base URL plus key; no other.
  With Messages and no model named, bill reading uses `claude-sonnet-5-5` and plain words
  `claude-haiku-5-5`; the cloud panel shows the model each feature is sent to. The cloud panel's
  rows are now Format, Requests go to, Bill reading, Plain words, Other features (mock changed
  first); the fixture's chat endpoint is a base URL.
- **FIXED** (round s45 check: built, found in the code; was labelled FIX) (s21, `s21-ocr-sheet-1.png`) `ai.ai-settings.local`, `.local-downloading`,
  `.local-ready`, `.local-download-failed` (mock states added first): the Reader row is the
  attached ocrs reader's state. With its model files not there it says which and offers "Download
  the OCR models" (a button, pressed by a click or, after Tab, by Space; both are tested). It runs off the
  UI thread with the app's fetcher only when pressed, from the two fixed URLs; a file whose SHA-256
  is not the recorded one is not kept, and the note says so with both checksums. The Network row
  names the download as the one connection. Opening a company attaches a reader that loads
  nothing; the models load on first use and are kept. Owner decisions 2026-11-27 (OCR is ocrs;
  the download with the owner's permission and the two checksums, relayed by the coordinator).
- **DELIBERATE** the language row stays "Not installed": no local language model is linked; only
  bill reading has a local reader.
- **LATER (AI)** `.local-ready` and `.local-downloading` are captured with the capture tool's
  reader and held fetcher; no capture shows real model files loading, and the real fetcher
  (`UreqModelFetch`) and `OcrsReader` over real files are wired in the real window only, unrun in
  tests. The models folder is `ocr-models` under the app's config folder.
- **BUILT** (s21, `s21-cloud-sheet-1.png`) the cloud bill read, asked per document
  (coordinator decision 2026-11-27). On the cloud tier `read_bill_photo` sends nothing and returns
  `NeedsConsent`: mock states `ai.purchase-bill.cloud-send`, `.cloud-reading`, `.cloud-declined`.
  The confirmation names the format, URL and model, and offers the ocrs text with each identifier
  replaced (the default when the reader can read the file, shown exactly as sent) or the file
  itself. The API takes PNG, JPEG or PDF (PDF to the Messages format only, which has a document
  block; the chat-completions format takes images only). Since round s112 the screen opens JPEG and
  PDF too, so all three reach the confirmation.
  Enter sends, Esc logs `CloudConsent { granted: false }`; Esc while the provider reads keeps no
  answer that arrives later and logs `ReadFailed` saying so. The reply is read back as OCR lines at `NEEDS_REVIEW_PERMILLE`, each citing the
  numbered line it copied (text) or none (image); a number not printed on the bill, a bad citation
  or an extra field is refused. Tests use recording transports and a loopback HTTP server, never
  the network. The app attaches the system transport when a company opens and follows the tier
  and settings.
- **LATER (AI)** the cloud reading state is captured with the worker held, so no capture shows a
  real provider's answer; `UreqTransport` is unrun in tests. The image path's draft depends on
  what the provider returns: its lines carry no box on the photo (`bbox` zero), so the review
  screen cannot outline them. The not-sent note has no cross icon and its buttons sit under it
  rather than inside it (mock `cloud-declined`); the bill screens' header lacks the mock's Read
  another button and subtitle (all `purchase-bill.*` states, older than s21).
- **LATER (AI)** the form's text fields are egui's single-line edits, shorter than the mock's
  `.fld input` boxes.
- **LATER (AI)** `ai.ai-settings.cloud`: the Removed before sending card keeps the 1.0 app's wording
  ("Bank account numbers and IFSC codes", "PAN, GSTIN and Aadhaar numbers"), which names what the
  redaction module removes; the mock's shorter rows omit IFSC and GSTIN. The mock's table switches
  have no width (a mock CSS gap: `.switch` is an inline span), so its On columns look empty.
- **DELIBERATE** no tier is chosen by default; the log headers are the company file's columns; the
  "Current" badge is a border only; the report list shows for every tier.
- **LATER (AI)** (1.0.x) plain-words entry drafts nothing. With AI on (round s21 C,
  `ai.quick-entry.proposal`, `.unknown-ledger`, `.loading`, `.rejected`, `.not-installed`,
  `s21-c-sheet-1..3.png`): the sentence goes through the API's one gate (tier, feature switch,
  provider status) to the provider and the real `nl_entry` reader; the draft is stored (it also waits
  in the review queue), checked by the engine with today offered as the date, and drawn from the
  engine's voucher. Ctrl+A posts through the engine, Alt+D records the rejection; both are in the AI
  activity log. With no provider (this build) the box is off and "No local model can run." offers F5/F6.
- **LATER (AI)** `ai.quick-entry.hinglish`: the reader drafts no account from "NEFT", no bill reference
  ("SI/0401 ke against") and no date from a bank line, so the state is not captured.
- **FIXED** (round s45 check: built, found in the code; was labelled FIX) (s21 follow-up, `s21-qe-sheet-1.png`) `ai.quick-entry.proposal`: the account's balance box
  ("<ledger> now" and "After (engine)", both from the trial balance through `Api::balance_change`;
  the capture's Saptagiri figures, 7,27,524.50 and 7,02,524.50, are the engine's and equal the
  mock's), the narration in a field, the lock-date check line ("21 Nov 2026 is after the lock
  date."), the "Try" sentences (a click reads one) and "High confidence" after the bars (mock `conf`,
  index.html:962; the review queue's band reads the same way now).
- **DELIBERATE** `ai.quick-entry.proposal`: the source chip says "Test provider" where the mock says
  "Local model": the captures run the fixed-answers provider, never a model, and the chip names the
  provider that answered. The balance box names the whole ledger ("Saptagiri Commercial Bank A/c
  now"); the mock's "Saptagiri" is a short form no master stores. The narration field is read-only:
  edits go through Enter (the voucher form), so the draft and what was accepted stay one thing.
- **LATER (AI)** `ai.quick-entry.proposal`: no PY/0315 duplicate warning (no engine check finds an
  earlier voucher for the same rent; the assistant may not assert one) and no "Why Rent and not
  Sharma Properties?" line (the reader explains nothing); "Sharma Properties" is not marked in
  "Read as:" (the reader reports source ranges for the amount and ledger names only); the Prop
  footer keeps the kit's Edit, Reject, Accept order (Accept last keeps the disabled state of a
  blocked draft from greying the other two in a wrapping row).
- **LATER (AI)** `ai.quick-entry.unknown-ledger`: the Dr ledger is red text, not a picker; no Alt+C to
  create it; the check line is the engine's ("create these ledgers first: Ramesh") where the mock
  says "Dr ledger is missing, so the voucher cannot balance yet."; no "Cash balance after paying"
  line (DELIBERATE: the engine computes a balance only for a voucher it can check, and a draft with
  a missing ledger is none); the narration and the lock line show here as on the proposal, where the
  mock leaves them out; the confidence reads Medium (the recorded answer's 800 per mille) where the mock shows Low;
  the Cr amount is tagged "your words" since the engine made no voucher to balance.
- **LATER (AI)** `ai.quick-entry.rejected`: no reason buttons (Wrong ledger, amount, account); the
  rejection is stored without a reason. Accept stays on the screen with "Payment <number> posted."
  where the mock goes to the day book. Enter "Edit in the voucher form" says it is not built yet.
- **DELIBERATE** `ai.quick-entry.accepted` stays on the screen with the card marked Accepted and
  "Payment PY/0319 posted." (the mock was changed to match in round C); `.idle` and `.read-failed`
  were added to the mock in round C, the failure text being the reader's own words.
- **LATER (AI)** `ai.quick-entry.loading`: Esc does not cancel the read; the key bar lists the idle
  keys. The "Try" sentences of the `ai=on` mock are the two the reader drafts (the Mehta Agro one
  needs a bill reference, which the assistant never proposes; the mock was changed first). Hindi words for the new lines are unsourced.
- **FIXED** (round s45 check: built, found in the code; was labelled FIX) (round E) `ai.ask.idle`, `.result`, `.unsupported` and `.failed` are built on Ask your
  books with the assistant (mock states added first; `s21-e-sheet-1/2`). `Api::ask_books` runs the
  question through the gate, checks the provider's `ReportQuery` against the question (dates and
  ledger names it states), resolves it to an engine report (a ledger's vouchers need exactly one
  ledger; a ledger named for a whole-books report is refused, never dropped) and runs it with
  `Api::report`. The card draws the engine's `Report` only: the chips are its title and dates,
  every figure a cell. Ask and the palette share one default-period rule
  (`ledgerly_api::default_report_params`). Enter opens the full report; Alt+D dismisses.
- **DELIBERATE** `ai.ask.result`: the mock's earlier result (receivables overdue more than 30
  days, sorted by days overdue) needs a filter and a sort a `ReportQuery` does not carry; the
  `ai=on` result is Bills receivable as the engine opens it, and a report wider than four columns
  shows its last column and says how many more the full report has.
- **LATER (AI)** `ai.ask.result` Ctrl+A "Save as report" (shown blocked with the reason), a drill
  from a row of the card, and an Alt+D that logs the reading as wrong (Alt+D only dismisses; no
  AI event kind records it). `ai.ask.loading` is not captured (it lasts one frame with the test
  provider) and Esc does not cancel a question in flight.
- **LATER (AI)** `ask.low-confidence`: a `ReportQuery` has no confidence and no second reading.
- **LATER (AI)** the lead words "Unsupported." and "Not read." are not bold in the app's note, and
  the provider chips in the card head are plain text, as on the plain-words card.
- **FIXED** (round s45 check: built, found in the code; was labelled FIX) (round G, coordinator 2026-11-27) an ask the engine cannot run is logged as its own AI
  event kind, `NotRun` (log text "Not run: ..."), and a report engine error after the provider
  answered is logged as `NotRun` before the error is returned (it went back unlogged before).
  Entries written before keep their bytes and record hash and still read as `ReadFailed`
  (`ledgerly-store/tests/s21_ai_event_compat.rs`, constants observed on the pre-change tree). A
  file with a `NotRun` entry does not open in a build from before this change.
- **BUILT** (round s23) `gst.recon-explain` and `gst.recon-explain-asking`: X on a 2B record whose
  value differs asks the assistant which cause from a fixed list (`DifferenceCause`) most likely
  explains it. The provider's answer is the cause's name and nothing else; the engine keeps it
  only when it fits the row's own figures (`DifferenceCause::fits`), else the read is logged as
  failed. The new typed proposal `ReconExplanation` keeps no amount: the card's two sentences are
  templates filled from figures the engine recomputes from the books and the 2B file each time it
  is drawn, and an explanation whose row no longer differs, or whose cause no longer fits, is
  stale and cannot be accepted. Ctrl+A accepts (posts nothing; logged `DraftAccepted` with no
  voucher), Alt+D rejects, Esc closes the card; while asking, Esc stops and nothing is kept.
  `ledgerly-app/tests/s23_recon_explain_screen.rs` puts numbers around the cause in the provider's
  reply and checks none reaches the screen. A new mock state, `gst.recon-explain-asking`, covers
  the wait.
- **DELIBERATE** (coordinator, 2026-11-27) the mock's card also offers a draft fix (the freight
  line added to PB/0144). It is not built: the provider returns only a cause with no payload, so
  there is no amount to draft from, and a fix stays the user's own alteration of the voucher.
- **LATER (AI)** the Review queue does not list open 2B explanations; its unlisted reason says
  they are decided on GST returns.
- **LATER (AI)** the card's document chip names the 2B document number (`2B record NST/1145`),
  not the mock's row label `G2`, which the app's table does not show.
- **DELIBERATE** (owner, 2026-11-27) OCR is `ocrs` (MIT OR Apache-2.0; `default-features = false`
  with `onnx`, and `rten` with `onnx_format`; `cargo deny check` passes). `ledgerly_assist::ocr_models`
  names the two model files and their fixed URLs (from the ocrs 0.14.0 crate's
  `examples/download-models.sh`), says Not installed while they are missing or do not load, and
  downloads only on request, keeping a file only when its SHA-256 matches. Nothing was downloaded.
- **FIXED** (round s45 check: built, found in the code; was labelled FIX) (owner allowed one fetch, 2026-11-27) the OCR model checksums are recorded: the SHA-256
  of the two files the coordinator fetched from the fixed URLs (2,499,479 and 9,713,177 bytes). A
  download keeps a file only when its hash is that one, and stops at the first that differs.
- **DELIBERATE** (coordinator, 2026-11-27) ocrs gives no confidence, so every value it reads
  carries the lowest confidence, "needs review" (`ledgerly_assist::review::NEEDS_REVIEW_PERMILLE`,
  0). No figure is invented. Such a value is kept only when the person confirms it
  (`DraftEdits::confirmed`, logged in the accept's human edits as `confirmed`); while any read field
  is unconfirmed the engine check blocks on it, so a printed total is never silently left out of
  the comparison. `OcrModels::read_png` reads a PNG with the loaded models (boxes from the
  characters, empty lines left out). Checked once by hand with the owner-fetched models on
  2026-11-27: a bill drawn in the reader's `Label value` layout came back line for line and the
  reader drafted the drawn values (fixture `ledgerly-assist/tests/fixtures/ocrs/bill-left.*`).
- **FIXED** (round s45 check: built, found in the code; was labelled FIX) (round G) `ai.purchase-bill.needs-review` is built (mock state first; capture fixture
  `GodavariBillOcrs`, the bill fixture at the needs-review confidence; `s21-review-sheet-1/2`).
  Each value read by ocrs is tagged "needs review" with a Confirm button until confirmed, then
  "you confirmed"; the check counts the values still waiting and Accept stays blocked on them. A
  line that names no ledger is chosen in its select and is not counted as a value to confirm (as in
  the mock). The card now always shows the supplier GSTIN and the printed tax, as read or "Not
  read" (mock `ledger-lines` and `needs-review` updated): before, a read GSTIN or tax that needed
  review had no Confirm anywhere on screen, so the draft could never be accepted.
- **LATER (AI)** a bill whose amounts are printed right-aligned, apart from their labels: ocrs
  returns the labels and the amounts as separate lines (fixture `bill-right.*`, observed), and the
  reader reads `Label value` on one line only, so it reads no amount from such a bill.
- **FIXED** (round s45 check: built, found in the code; was labelled FIX) (round D) `ai.purchase-bill.choose`, `.reading`, `.ledger-lines`, `.rejected` and
  `.error` are built on the bill photo screen with the assistant (mock states added first;
  `s21-d-sheet-1/2`). The photo is drawn with a box and label on each value the reader took; the
  taxable line has a ledger list the person chooses from (`DraftEdits::line_ledgers`, logged as a
  human edit); the engine total is the engine voucher's party line, shown only when the engine
  makes the voucher, never a sum on screen.
- **LATER (AI)** `purchase-bill.proposal`, `.low-confidence`, `.mismatch`: the mock drafts item rows
  (qty, rate, items matched to masters); the reader reads item rows since round s112 (below), but
  the app drafts ledger lines (`ai.purchase-bill.ledger-lines`, added to the mock for this). Ctrl+I "Show source"
  and Enter "Next field" are not built.
- **LATER (AI)** `ai.purchase-bill.accepted` capture: Accept is reached only after choosing a ledger
  in a list, which the capture tool cannot drive; it is covered by the app test
  `choosing_the_purchase_ledger_lets_the_engine_balance_and_accept_post_it`. On the sample company
  the Rupa Polymers bill would then stop at the engine's Unsupported verdict (a supplier outside
  the company's registration state, `validate::check_supplier_state`) and Rupa is bill-wise (a
  draft proposes no bill allocations), so Accept stays off there; recorded, not hidden.
- **LATER (AI)** the place of supply is not asked on the bill screen, so a GST purchase draft in a
  registered company stays Unsupported ("the place of supply is never guessed"); an owner/design
  decision whether to take it from the supplier master.
- **LATER (AI)** `purchase-bill.duplicate` (no engine check finds an earlier read of the same image or
  bill number), `.cloud-consent` (superseded by the built `.cloud-send`), JPEG
  and PDF on the screen (the reader opens both since round s112, below; the API still hands it a
  PNG only, and the screen refuses the others with a typed reason), and
  keeping the image with the voucher (no image store; the choose text says so, mock changed first).
- **BUILT (AI, not in this release)** (round s112) the bill reader, in `ledgerly-assist`: amounts
  beside or under their labels, a slight tilt, the supplier apart from the buyer's block, item
  rows, the tax summary's total row, JPEG and PDF files. Measured on drawn bills only:
  `docs/status/2026-12-26-bill-reader-measured.md`. On eleven designs it was not tuned
  for it read 44% of a PDF and 29% of a picture (real `ocrs`); no real photo was read.
- **LATER (AI)** (round s112) for the reader to work in the app the API must call
  `ocr::read_bill_for` with the company's own GSTINs (`read_bill` does not know them, and marks a
  lone bare GSTIN for review), open files through `bill_file::read_bill_file`, and show
  `OcrReading::item_rows`.
- **LATER (AI)** (round s112) still left out or refused: a two-digit year; a
  round-off with no sign; a discount whose heading says neither per cent nor amount; `Sub Total`
  unless the tax follows it; `Amount` in a table that prints tax, unless the row shows it is before tax; the heads' totals of a tax table
  with no total row; an invoice number rule 46(b) does not allow; a table whose heading comes back as
  one text; labels in Indian languages other than a few in Hindi; a scan in fax, JBIG2 or JPEG 2000
  form or in several pieces; a PDF whose fonts do not name their characters, that needs a password,
  or is longer than 20 pages. Charges and discounts on the whole bill are named, not drafted.
- **LATER (AI)** (round s112) `ocrs` reads no Hindi, and its misread figures look right (`2,020.00` for
  `12,020.00`). `ocrs` knows the angle of each line, which `OcrLine` does not carry: with it the
  amounts of a small tilted page need not be left out.
- **LATER (AI)** (round s112) coverage of unfamiliar bills is low, and rises only with more label and
  heading words and more designs measured once. The screen must say so when no item table was found
  (`OcrReading::item_rows` is `None`), and show the picture beside each value from OCR: nothing
  recomputes an invoice number, a date or a name.
- **LATER (AI)** (round s112) a PDF's form fields and notes are not read, and text cut off by a
  clipping path is not told from text that shows. No fuzz target for the PDF path yet: the tests
  flip bytes and feed files made to hang.
- **LATER (AI)** Esc while reading is honoured only before the provider runs (`BillRead::Cancelled`);
  a read already past the provider stores its draft, and the screen says it waits in the review
  queue. No app test drives Esc mid-read (it races the worker).
- **LATER (AI)** the AI-off note's AI and privacy button is a secondary button; the mock's is a ghost
  (the kit has no ghost `ButtonKind`).
- **DELIBERATE** Ask's box holds a hint and is disabled and the key bar lists only the name, because
  nothing would answer a typed question.
- **LATER (AI)** `purchase-bill.offline-ai` has no form or image beside it and its head lacks "Read
  another" (Ctrl+Alt+O); the key bar is named "Bill photo".

## Setup (`setup.*`)

- **FIXED (round s35)** keyboard presets per company: `Company::keyboard_preset` stores the
  company's preset (none means classic, spec section 7). On the Keyboard map, the Save key of the
  keys in use makes the shown tab the company's preset (mock `keys.standard`, then
  `keys.standard-in-use`); the shell, voucher entry, item invoice and the stock screens follow it,
  so a company on the standard keys saves with Ctrl+S and leaves Ctrl+A to text fields
  (`tests/s35_keyboard_preset.rs`). A stored name no preset has is said in the shell, not guessed.
  **FIXED (round s42)** setup's Keyboard step is back (mock `setup.keyboard`), between Features and
  Backup: Classic accountant keys or Standard desktop keys, Up and Down choose, and the new company
  is created on the preset chosen (`Company::keyboard_preset`; `tests/s5_setup_look.rs`). Round s29
  removed it because its choice was not stored (UX review F-05); it is stored now.
- **FIX** rebinding single keys: `Keymap::rebind` does it and is tested, but the Keyboard map has no
  way to change a key and the company stores only the preset.
- Fixed in s23: the Backup step stores its folder (empty means `Backups` beside the file) with a
  Daily schedule and 7 restorable versions, the defaults of help.tallysolutions.com/local-backup/
  (read 2026-11-27); the other choices are on Backups and updates.
- **DELIBERATE** release 1.0.0 ships without the AI assistant (owner decision of 2026-11-26). Since
  round s29 (UX review F-05) setup has no AI step while `release::ai_enabled()` is false, in the
  app and in the mock (`setupSteps()` with `AI_IN_RELEASE=false`): five steps, Start, Company,
  Features, Backup, Done. Every company the wizard creates is Off. One switch, `release::AI_IN_THIS_RELEASE`,
  brings the AI screens back; the sidebar's Plain-words entry, the palette routes and the purchase
  form's Bill photo button and Ctrl+Alt+O are hidden until then.
- **DELIBERATE** the import card on Start opens the Import screen with no company open; that screen
  says to create or open one first and offers Back to setup, as the mock's `import.no-company` does,
  so nothing can finish wrongly.
  Its hint says so: create the company first, then import a whole company from a running app or
  masters and vouchers from an XML file.
- **FIXED (round s46)** the import screen's step-by-step path is connected. "Look for a running app"
  lists the companies of the app at the one-step form's host and port (`Api::find_tally_companies_http`;
  nothing listening says the port), the choose step picks the first and shows the period the import
  uses, Enter (or Pull this company) hands the chosen company to the one-step import, and Enter after
  it imported runs the check against the other app as step 5, with its print. Esc on the choose step
  goes back to Detect; after a refused or failed pull, Esc goes back to the choice. Mock states
  `import.wizard-detected`, `-pulling`, `-map`, `-pulled` and `-reconcile` (round s45, changed in s46). Tests: `ledgerly-app/tests/s46_import_stepwise.rs`,
  `ledgerly-api/tests/s46_tally_companies.rs`.
- **FIXED (round s46)** the step-by-step import's map step: the chosen company is read and mapped
  without writing (`Api::prepare_tally_import_http`), the map step shows the counts read by kind and
  by voucher type, the changes the import writes and everything it leaves out (a warning does not
  block; a refusal blocks and Import is disabled), Enter writes it (`Api::commit_prepared_import`,
  refused when the books changed since the read), Esc goes back and writes nothing. Mock
  `import.wizard-map`, `-map-refused`, `-pulled`; tests `s46_import_stepwise.rs` and
  `w3_tally_import.rs` (prepared import). The one-step import is now the same read and write.
- **FIXED (round s47)** progress counts and Cancel while the step-by-step read runs: one row per
  master part with the count read (and the warnings its reply raised: stock categories are not read
  by the import), then the vouchers read so far in date windows and the last date read, then the
  check for vouchers outside the period (`ledgerly_tally_bridge::pull::PullWatch`, filled by
  `pull_watched`; `Api::prepare_tally_import_http_watched`). No total and no percentage: the read
  does not know how much the other app holds until it ends, and a window refused for the voucher
  limit is asked again in halves. Esc (or Cancel) stops the read between requests; the request
  already sent finishes first (`import.wizard-pull-cancelling`), nothing is written, and the replies
  read so far stay in the capture folder (`-pull-cancelled`). A read that ends after Esc with a map
  is dropped. Leaving the screen cancels a read still running. Tests: `b2_pull.rs` (the_watch_*),
  `w3_tally_import.rs` (watched read, cancelled read), `ledgerly-app/tests/s47_import_progress.rs`.
  The one-step import still reports nothing until it finishes (it is the same read; its form has no
  progress area in the mock).
- **FIXED (round s47)** step by step from an exported XML file (spec 6.7 step 5, the offline path):
  Read exported file lists the file by its name with the import period (`Api::find_in_export_file`),
  Enter reads and maps it writing nothing (`Api::prepare_tally_export_file`, through
  `ledgerly_tally_bridge::import::import_export_file` / `repull_export_file`: the live pull's parsers
  and mapping, so the same company live and as a file gives the same events), the map step and
  Enter write it as one change. The live rules hold: a first import only into a new, empty company,
  a pull again matched by GUID with a backup first; vouchers outside the period are left out and
  named. A file is read in one go, so it shows no per-part counts and has no Cancel; there is no
  running app to check against afterwards (the mock's `import.wizard-file-imported` says so). A
  file holding both non-zero openings and vouchers warns that its openings are taken as given: the
  export screen's "Export closing balance as opening balance" (help.tallysolutions.com/export-data-in-tally/,
  read 2026-12-07) is not recorded in the file, and with Yes they would count twice. Tests:
  `ledgerly-tally-bridge/tests/w3_import.rs` (file), `ledgerly-api/tests/w3_tally_import.rs`
  (exported file), `ledgerly-app/tests/s47_import_file.rs`. Mock `import.wizard-file-chosen`,
  `-file-reading`, `-file-imported`.
- **DELIBERATE** the step-by-step pull offers no later first year: the period starts at the books'
  beginning (`import_range`), as the one-step import's does. The other app's opening balances come
  as at its own start, so vouchers from a later year alone would leave the earlier years' movements
  out of every balance.
- **FIXED (round s67)** the step-by-step pull offers an earlier last year: on the choose step Left
  and Right choose the financial year the import ends with, from the year of the books' beginning
  to the current one, and the period shown and the read end on its 31 March (mock
  `import.wizard-last-year`; `Api::set_import_last_year`, `import_range_through`;
  `tests/s67_import_last_year.rs`, `w3_tally_import.rs`, `w3_import.rs`). The one-step import still
  takes no period and resets the choice.
- **FIXED (round s32)** F11 on the Features step: the step says "F11 changes this later." as the
  mock's step does, and F11 opens the open company's details with its Features card (round s30,
  `tests/s30_company_details.rs`; the product's F11 Features,
  help.tallysolutions.com/keyboard-shortcuts-tally-prime/, read 2026-12-05). During setup there is
  no company yet, so F11 there has nothing to open: the step itself is the feature list
  (`tests/s29_setup_scope.rs`).
- Round s29 (UX review F-05): the Features step lists only rows that are a working switch
  (Inventory, GST, Bank reconciliation, Bill-wise tracking, Cost centres). The mock's e-Invoice JSON
  row (e-invoice JSON is made from its own screen, with no company switch) and Multiple currencies
  row (always on, under Currencies) were disabled switches and are gone from the mock and the app.
- **DELIBERATE** the "Company file" field is ours (the wizard writes a file); City is kept as the
  first address line because `Address` has no city field.
- **DELIBERATE** the mock's sample is prefilled and the wizard starts blank; refusals are a toast.

## Backups and updates (`backup.*`, round s23)

Sources (read 2026-11-27): help.tallysolutions.com `local-backup`, `restore-backup-data`,
`release-notes-tallyprime-7-0`, `data-migration-faq`.

- **FIXED (round s32)** a scheduled backup on close: closing the company (closing the window,
  opening another company, leaving a shared one) takes the backup when one is due, after any work
  still queued, before the file is let go (`ledgerly-app/tests/s32_backup_days_screen.rs`). The
  screen's note says "when you open or close the company" (mock `backup.default`).
- **DELIBERATE** a scheduled backup while the app is closed: Ledgerly runs no background service.
  `ledgerly backup <file> --if-due` is the answer for a system scheduler (cron, Task Scheduler),
  under Advanced on the screen.
- **NOT BUILT** the Once frequency: help.tallysolutions.com/local-backup/ (re-read 2026-12-25)
  lists Once beside Daily, Weekly and Monthly but does not say what it does (one backup at a set
  time, or one at the next opening); building it would be a guess.
- **FIXED (round s32)** Weekly or Monthly on chosen days or dates: "For Weekly or Monthly
  schedules, you can select multiple days of the week or multiple dates of the month as needed"
  (local-backup page, read 2026-12-06). The Backups screen shows "On these days" (Mon to Sun) for
  Weekly and "On these dates" (1 to 31, by commas) for Monthly (mocks `backup.weekly-days`,
  `backup.monthly-dates`); the backup is due once a chosen day or date has come since the day of
  the last scheduled one, counted in India time as the screen shows times. None chosen keeps seven
  days or one month. `ledgerly-api/tests/s32_backup_days.rs`, `ledgerly-app/tests/s32_backup_days_screen.rs`.
- **DELIBERATE** a chosen date the month does not have (31 in February) is the month's last day,
  the rule the monthly schedule already uses for one month after 31 January; the page does not say.
- **DELIBERATE** the schedule's "Time": it runs when the company is opened or closed, not at a
  time of day (no background service, above).
- **FIXED (round s49)** incremental backups: "Incremental (default, recommended): Takes a full
  backup once, and only backs up changes made since the last backup." and "Full: Takes a complete
  backup every time." (help.tallysolutions.com/local-backup/, read 2026-12-07). The Backups screen
  has "Method of backup", Incremental by default, or Full (audited setting `backup.method`); the
  list shows a backup of changes as "Changes only", and restoring it names the full backup it reads
  (mocks `backup.default`, `backup.restore`). A version of changes restores to exactly what a full
  backup taken at that moment holds, every table row for row, checked
  (`ledgerly-store/tests/s49_incremental_backup.rs`, `ledgerly-api/tests/s49_backup_method.rs`,
  `ledgerly-app/tests/s49_backup_method_screen.rs`).
- **DELIBERATE** how the changes are kept (the page does not say): a `<stem>-changes-<stamp>.ledgerly`
  file that is not a company file, holding the records after the scheduled backup before it byte
  for byte, with the password hashes, company record and checkpoints as they stand; restore finds
  the full backup and every backup of changes between in the same folder, checks each record's
  hash, and refuses by name, leaving nothing, when one is missing or damaged. The tables beside the
  log are rebuilt from the records and compared with a replay.
- **DELIBERATE** rotation with changes (the page says only how many versions are kept): a full
  backup is removed only together with its changes, once none of the newest "No. of Restorable
  Versions" builds on it, and a new full backup is taken when a chain has that many files, so up to
  twice the number less one can be on disk for a while. With 1 version kept every backup is full.
- **DELIBERATE** a full backup is taken instead of changes when the company's log does not continue
  the last scheduled backup (another file of the same name, or one restored from an older backup),
  when the last one does not restore, or when the tables beside the log were switched on since.
- **DELIBERATE** an encrypted company's scheduled backups are always full and encrypted: its changes
  are never written to a plain file. Manual backups are always full.
- **DELIBERATE** restore never replaces a file (the product offers Replace on restore): it writes a
  new file after checking the audit chain, and the open company is left as it is.
- **DELIBERATE** the backup before an upgrade on open is always taken (the product's migration asks,
  and its default is No). Without a verified backup nothing is upgraded and the file opens as it was.
- **DELIBERATE** a backup before a schema migration: the store has one schema version
  (`SCHEMA_VERSION = 1`), so there is nothing to migrate yet. The upgrade on open covers the
  predefined ledgers only.
  Round s32 audit: there is one schema version, so there is nothing to back up before; the first
  migration adds the backup with it.
- **DELIBERATE** on upgrade, a ledger named Profit & Loss A/c (or Cash outside Cash-in-Hand) that
  is not the predefined one is left alone and reported as not added, because taking its role would
  move a balance.
- **DELIBERATE** the update check is off by default, asks only the GitHub releases API of this
  project, offers a release only when `SHA256SUMS.txt` and GitHub's digests agree, and never
  downloads or installs; the user downloads from the release page.
- **FIXED (round s32)** the hash of a file the user picks is checked on the Updates tab too: once
  a check has found a newer release, C ("Check a downloaded file") picks the file and says whether
  its SHA-256 is the release's for its name, giving both hashes and "Do not run it" when not (mock
  `backup.updates-file-matches`, `.updates-file-differs`; `update_check::check_download`,
  `ledgerly-api/tests/s32_update_file_check.rs`, `ledgerly-app/tests/s32_update_file_check_screen.rs`).
- **BLOCKED (owner)** code signing: the release workflow's SignPath step is skipped until the project's
  signing account and secrets exist (`docs/signing.md`); the `.zip`'s programs stay unsigned.
  Round s32 audit: it waits on the owner's signing account and secrets, not on a source or on code.
- **DELIBERATE** a backup before import is offered for the import from a file into a company with
  data (the file form's Yes or No, as the import help page has it). The import from a running app
  over HTTP takes none: it only goes into a company that holds nothing but the seed (`Api::import_tally_http`
  refuses any other before contacting the app), so there is nothing to lose.
- **DELIBERATE** backup times are shown in India time (UTC+05:30), as every date in the app is.

## Print (`*.print-preview`, `*.print-config`, `*.print-range-error`, `*.print-busy`, `*.print-saved`, `*.print-failed`)

Ctrl+P (or the Print preview button) prepares the PDF on the worker, shows the pages the print
engine laid out with the mock's card (paper, pages, destination, Save as PDF, Close), and Save writes
the same bytes. Flow per "How to Print Invoices/Reports in TallyPrime"
(help.tallysolutions.com/print-invoices-reports/, read 2026-11-25): print, preview, then print.
Printed reports use Indian digit grouping and the screens' Dr/Cr rule; profit and loss prints as the
two-sided account, the balance sheet as one vertical statement, the trial balance as Debit and
Credit (`ledgerly_reports::print_text` places the engine's figures only).

- **MATCHES** print configuration as the help page documents it
  (help.tallysolutions.com/configure-for-print-export-share/, read 2026-11-26): the card holds
  Paper (A4 or A5), Copies, First page number and Pages to print (`3`, `2-4`, `1, 3-5`; blank is
  all); Update preview (Enter) prints again with them and the preview shows the new pages. A
  range that selects no page of the document, or a setting that is not a number, is said under the
  field and the preview keeps its last good pages (`profit-and-loss.print-range-error`). Pages are
  numbered from the first page number and a range selects by the printed number.
- **DELIBERATE** the settings the engine cannot produce are not drawn: margins, Type of Copy and
  Show Page Number (the page number always prints) and "Set Preview as Default" (there is no stored
  preference to set). The printer is chosen in the card since round s49.
- **DELIBERATE** Copies repeats the kept pages in the one PDF, in order; the card says "1, in 2
  copies". Round s49: Print sends that same PDF as one job, so the printer prints the copies one
  after another (no copies option is given to the print service).
- **MATCHES** the day book and the payment, receipt, journal, contra and purchase vouchers print
  through the page renderer (`day-book.print-preview`, `journal.print-preview`). The help pages
  give no layout for them, so they follow the screen: the day book prints the shown period with
  Particulars, Date, Voucher type, Voucher no., Amount and Narration (the screen's Entered by and
  Origin are audit facts and are not printed; Status and Narration are dropped when empty); a
  voucher prints "<Type> Voucher" with its ledger lines as Particulars, Debit and Credit, an items
  band for item lines, the total, and Reference and Narration. The mock has one state for each
  family; `journal.print-preview` stands for payment, receipt, contra and purchase too.
- **FIXED (round s49)** printing to a device: "In the Print Configuration screen, select
  Printer." and "Press P (Print) to print the invoice." (help.tallysolutions.com/print-invoices-reports/,
  read 2026-12-07). The print preview's card has a Printer row (the system's print queues, the
  default first and marked) and Print (P, when no field of the card is being typed in; Ctrl+P stays
  Save as PDF). The pages are sent as the preview rendered them, through CUPS (`lp -d <printer> -t
  <title> -`, the queues from `lpstat -e` and `lpstat -d`; man pages lp(1), lpstat(1), CUPS
  2022-05-02, read 2026-12-07), off the screen's thread. The notice says "Sent to the printer" with
  the request the service gave, or the service's own words when it refused; with no printer set up,
  or no print service, Print is off and the card says why. Mocks `profit-and-loss.print-preview`,
  `.print-sent`, `.print-send-failed`, `.print-no-printer`; `ledgerly-app/tests/s49_print_device.rs`.
- **DELIBERATE** "Sent to the printer", never "printed": the print service queues the job and its
  own queue says when it is printed.
- **NOT BUILT** (checked again round s111) printing to a device on Windows: there is no `lp` to ask, so the card says to save
  the PDF and print it from its viewer. Sending a PDF to a chosen Windows printer needs a PDF
  renderer we do not have.
- **FIXED in part (round s111)** receipt notes, rejections in and out, stock and manufacturing
  journals and physical stock print under their voucher's name with what they hold
  (`pdf/goods_doc.rs`; no help page gives a layout). **NOT BUILT** memorandum and reversing journal
  vouchers, and a goods voucher with ledger lines: refused by name (so are
  cancelled vouchers, an
  optional credit or debit note and an optional accounting voucher answer Unsupported with the
  reason). Re-read on 2026-12-08: the print page
  (<https://help.tallysolutions.com/print-invoices-reports/>) names one rule, "If the voucher is
  marked as optional, then it will get printed as a Proforma Invoice", under printing an invoice
  (built for the optional sale); the Printing FAQ (<https://help.tallysolutions.com/printing-faqs/>)
  says nothing of memorandum, cancelled or optional vouchers; the Print Documents page
  (<https://help.tallysolutions.com/print-documents/>) names a "Cancelled" watermark only as a
  template customisation. No page says what title or layout these vouchers print under, and a
  guessed title would mislabel a document. Missing source.
- **FIXED (round s56)** an optional sale prints as a Proforma Invoice: "If the voucher is marked as
  optional, then it will get printed as a Proforma Invoice"
  (<https://help.tallysolutions.com/print-invoices-reports/>, read 2026-12-08). The page is the tax
  invoice's, every figure the stored voucher's, under the title "Proforma Invoice"
  (`ledgerly-print` pdf.rs `DocKind::ProformaInvoice`; test
  `pr2_pdf::an_optional_sale_prints_as_a_proforma_invoice`, seen failing:
  `s56-seen-failing/print-proforma.txt`). Changed assertion:
  `pr2_pdf::vouchers_that_are_not_tax_documents_are_unsupported` asserted an optional sale was
  refused; it now asserts an optional credit and debit note are. **DELIBERATE** the page names no
  number label, so the proforma keeps "Invoice No"; the invoice print has no mock state (the
  print preview's states stand for it). The API path (`Api::print_voucher_document_with`) passes
  the optional sale to the same renderer, tested in round s57:
  `s23_invoice_print::an_optional_sale_prints_through_the_api_as_a_proforma_invoice_on_the_chosen_setup`
  (seen failing with the proforma title knocked out: `s57-seen-failing/api-proforma-print.txt`).
- **DELIBERATE** an invoice with several HSN codes prints one tax-summary row for each code and rate:
  the screen's engine answer groups the lines by the item's HSN and rate, sums the unrounded heads
  and rounds once, and the print refuses (Unsupported) when an item has no code or the grouped rows
  do not add up to the stored GST. `sales-invoice.print-preview` shows SI/0412, as the mock's state
  does again.
- **DELIBERATE** the preview has no zoom; it scrolls. The app's paper is the full A4 or A5 page
  at the width of the pane, so a short document sits at the top of a tall white page; the mock's
  paper is cut to its content. The voucher preview's page head reads "Voucher SI/0412" and its
  crumbs "Day book" (the screen the voucher was opened from), where the mock reads "Sales invoice
  SI/0412" under "Sales invoice".
- **DELIBERATE** the printed invoice, day book and voucher pages are the engine's own layout
  (company address block, tax summary by HSN code, Particulars/Date/Voucher type/Voucher no./
  Amount/Narration); the mock's paper was written to the same content and wording.
- **DELIBERATE** the preview sets each text in the app's font inside the box the engine gave it
  (shrunk if wider): the PDF uses Helvetica, which the app does not embed.
- **DELIBERATE** the printed page has horizontal rules and bold only: the mock's vertical rule
  between the two sides and tinted section bands are not drawn; the balance sheet's rupee-sign
  heading prints "Amount" because the print font is ASCII-only (the print crate refuses other
  characters).
- **DELIBERATE** Ctrl+P is not on the key bars, as the mock's (index.html:1634).
- **DELIBERATE** the preview draws the whole sheet as the print engine laid it out (A4 or A5 with its margins,
  scaled to the pane), not the mock's card cut to the content: the page is what will print, and a preview that
  hid the margins or the empty foot would not show it. The mock's text is larger because its card is not a
  scaled sheet.
- **DELIBERATE** a voucher's preview reads as the entry screen names it ("Sales invoice SI/0412", crumb
  "Sales invoice", subtitle "Saved · party · date", as the mock). The app reaches it from the voucher view,
  which a drill from the Day book opens, so the crumb is Home, Day book, Sales invoice; the mock's is Home,
  Sales invoice because it has no such drill. Ctrl+P on an entry screen (every voucher screen and the item
  invoice) previews the voucher that screen saved last, headed the same ("Journal JV/0033", "Saved · date"),
  with the entry screen's own crumb; Esc returns to the empty next voucher (tests/s18_entry_print*.rs).
  Source: help.tallysolutions.com/print-documents/ and /print-invoices-reports/, read 2026-11-26.
- **FIXED (round s32), in part** voucher alteration: Enter on a voucher in the day book or the last
  level of a report opens it in alteration mode, as the product does ("Press Enter to open the
  transaction", help.tallysolutions.com/day-book-tally/; "Open such master or voucher in
  alteration mode", /edit-log-for-masters-transactions/; both read 2026-12-06), and Ctrl+Enter
  opens it for display (/keyboard-shortcuts-tally-prime/, read 2026-11-21). Contra, payment,
  receipt, journal, memorandum and reversing journal vouchers open on the accounting entry screen
  (mock state `journal.alter`) with their date, lines, bill references, cost centres and
  narration; Ctrl+A sends `AlterVoucher` for the same id and the screen returns to the report with
  "Altered ..." (`day-book.altered`). The type and number stay; everything the screen does not
  edit is kept from the stored voucher, and an untouched save is the stored voucher exactly (checked
  over every voucher of every sample company, `tests/s32_voucher_alteration.rs`). The engine's
  refusals (period lock, bills settled by later vouchers, a matched bank line) are shown in its
  words.
- **FIXED (round s42)** Ctrl+Enter on a voucher row of a ledger drill opens the voucher for
  display, as on every other report. It used to alter the ledger there, so the drill had no way
  to the read-only voucher (mock `balance-sheet.voucher`, its e-invoice card and pre-close form),
  since Enter alters. The shortcuts page has two Ctrl+Enter rows under Reports, "To drill-down and
  open a voucher for display" and "To alter a master during voucher entry or from drill-down of a
  report" (help.tallysolutions.com/keyboard-shortcuts-tally-prime/, read 2026-12-07); on a voucher
  row the first applies. Off a voucher row, and by its button, the side card's Alter ledger keeps
  Ctrl+Enter (`tests/s32_report_enter_alter.rs`).
- **DELIBERATE (round s32)** a voucher dated on or before the lock date opens for display only
  when opened with Enter, the Audit card saying "the books are locked to {date}, and a voucher
  dated on or before it cannot be altered", so nobody types into a voucher the engine will not
  save. The product's pages say only that the user "will not be allowed to alter" a voucher in
  the restricted period (help.tallysolutions.com/tally-prime/access-control-data-security/data-security-faq/
  and help.tallysolutions.com/security-levels/, read 2026-12-06), not whether it opens, opens
  for display or is refused at save; display only is our choice
  (`tests/s32_voucher_alteration.rs`).
- **FIXED (round s33)** sales, purchase, credit and debit note invoices, item and accounting
  mode, open on the invoice screen for alteration with Enter (mock `sales-invoice.alter`, then
  `day-book.altered-invoice`): party, place, sales or purchase ledger, reference, stock lines with
  their godowns and batches or the particulars, the party's bill references and the narration;
  the engine works the tax out again and Ctrl+A sends `AlterVoucher` for the same id. The number
  and the mode stay ("the option to change the type from Item Invoice to Accounting Invoice is not
  provided in the voucher alteration mode", help.tallysolutions.com/tally-prime/accounting/accounting-faq/,
  read 2026-12-06). Before the first save the engine is asked about the invoice as it opened; when
  its lines or tax are not the stored ones (the sample's opening bills carried in without tax, an
  invoice whose tax lines were stored in another split), the alteration is refused with the
  reason, because saving would change figures nobody touched. Every invoice of every sample
  company opens and saves back unchanged or is refused with a reason
  (`ledgerly-app/tests/s33_invoice_alteration.rs`).
- **DELIBERATE (round s33)** an invoice open for alteration shows no "balance now, after saving"
  line and asks no next number: the engine's balance after saving would count the stored invoice
  twice, and the number stays. (Round s53: the engine now answers for an alteration without the
  stored voucher; round s54 shows the balance line, FIXED under "Round s51: alteration captures".
  The next number is still not asked: the number stays.) The Order No. its lines carry is kept and not picked again: the
  engine's pending list already counts the invoice being altered, so picking from it would drop
  the Order No. from the lines this invoice billed in full.
- **FIXED (round s33)** stock journals, delivery, receipt and rejection notes, sales and purchase
  orders and physical stock vouchers open on their own screens for alteration with Enter (mocks
  `stock-journal.alter`, `stock-note.alter`, `order.alter`, `physical-stock.alter`): the date, the
  party of a note or order, the rows with their godowns, batches, tracking and Order Nos., and the
  narration; Ctrl+A sends `AlterVoucher` for the same id, the type and number stay, and the screen
  goes back (help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06: "Open
  such master or voucher in alteration mode"). The draft a stored voucher opens as must build it
  back exactly; one it does not (a manufacturing journal's cost allocation) is refused with the
  reason and opens for display
  (`ledgerly-app/tests/s33_stock_alteration.rs`).
- **DELIBERATE (round s33)** a stock journal open for alteration does not take Ctrl+H: a saved
  stock journal stays a stock journal, as an invoice keeps its mode in alteration (the accounting
  FAQ above). A manufacturing journal without a co-product, by-product or scrap line opens as the
  stock journal rows it is stored as, since the stored voucher carries no mark that it was worked
  out from a BOM, and the engine checks the altered rows as it checks any stock journal.
- **FIXED (round s33)** a cash sale whose buyer is its party and whose value was received in Cash
  (SI/0415 of the sample) opened for display only ("the invoice has no line on its party"). The
  product takes Cash or a bank as the Party A/c name of a cash sale with the buyer in Party
  Details ("Select Cash or Bank for cash sales and the party name for credit sales",
  help.tallysolutions.com/tally-prime/sales-process/sales-of-goods-services/, read 2026-12-06) and
  opens a saved voucher in alteration mode (help.tallysolutions.com/edit-log-for-masters-transactions/,
  read 2026-12-06). It now opens on the invoice screen (mock `sales-invoice.alter-cash`): the
  buyer, lines and narration are altered, the tax is worked out from the buyer as for any invoice,
  and the value stays on the cash or bank ledger it was received in, without a bill
  (`Api::invoice_gst_received_in`, `ledgerly-app/tests/s33_invoice_alteration.rs`).
- **FIXED (round s34)** the ledger a cash sale was received in was kept as saved in alteration,
  and a new invoice could not be entered with Cash as the Party A/c name and a separate buyer in
  Party Details. The sales page above documents both ("Select Cash or Bank for cash sales and the
  party name for credit sales"). The Received in box of a sale is now a field (mocks
  `sales-invoice.alter-cash`, `sales-invoice.alter-cash-credit`, `sales-invoice.cash-buyer`):
  another cash or bank ledger moves the value there, and emptied it makes a credit sale to the
  party typed, its New Ref named by the voucher's number as a new invoice's is. On a new sale,
  Cash or a bank typed as the party moves to Received in and the box takes the buyer; Enter on it
  left as the same ledger makes that ledger the party, as before. A credit sale is turned into a
  cash sale the same way, by typing Cash as the party (`ledgerly-app/tests/s34_cash_sale.rs`:
  SI/0415 to Shree Ganesh Traders on credit, 10,122.00, and on the bank). A purchase keeps the
  ledger it was paid from as saved (its Received in box stays read-only); the pages read document
  the cash sale only.
- **FIXED (round s34)** a stock voucher with a line spread over two or more godown allocations (a
  stock journal, delivery, receipt or rejection note, or physical stock line) opened for display
  only. The product splits one stock line over several godowns, each with its quantity (Stock Item
  Allocations, help.tallysolutions.com/tally/inventory-storage-using-godowns-locations-tally/, and
  the godowns FAQ, read 2026-11-29) and alters a saved voucher like any other
  (help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06). The line now opens
  with its first godown on the row and each further godown on an allocation row under it (mock
  `stock-journal.alter-godowns`): the godown and quantity are typed, the batch is kept as saved,
  the rate is the line's, Enter runs from the rate through each allocation, and Ctrl+D on one takes
  that godown off the line. The line's quantity and amount are the sums of the allocations, each its
  quantity at the line's rate in whole paise (`screens/godown_spread.rs`,
  `ledgerly-app/tests/s33_stock_alteration.rs`). An order's lines carry no godown on the order
  screen, so an order is not affected.
- **FIXED (round s34)** a further godown allocation has its own Rate box on the stock journal and
  the delivery and receipt notes (mock `stock-journal.alter-alloc-rate`): empty reads the line's
  rate, shown as the box's hint; Enter goes from the allocation's quantity to its rate. A stored
  allocation whose amount is not its quantity at the line's rate opens with its own rate (the
  amount over the quantity) and saves back as stored; one whose amount is no typeable rate (3 for
  1,000.00) still opens for display only, saying why. A manufacturing journal's Destination rates
  stay the engine's (`screens/godown_spread.rs`, `ledgerly-app/tests/s33_stock_alteration.rs`).
- **DELIBERATE (round s34)** a further allocation's batch is shown as saved and not picked again on
  the row, and a physical stock count's further godowns show no book quantity (the column is the
  row's godown's). A new voucher on these screens still enters one godown per row; the invoice
  screens' Stock Item Allocations panel is where a new line is split.
- **FIXED (round s34)** a manufacturing journal with a co-product, by-product or scrap line (a
  cost allocation) opened for display only. The product alters a saved manufacturing journal like
  any voucher (help.tallysolutions.com/manufacturing-journal/, read 2026-11-29, and
  help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06); a co-product,
  by-product or scrap line's amount is the Effective Cost times its % of Cost Allocation and the
  primary item takes the rest (the release 6.3 page cited in `ledgerly-stock` `manufacture.rs`). It
  now opens on the stock journal screen with a % of Cost column on the Destination (mock
  `stock-journal.alter-mfg`): the Source rows, the Destination quantities and each row's % of Cost
  are typed; the Destination's rates and amounts are the engine's, shown as saved until something
  changes and as a dash until Ctrl+A works them out again (`Api::manufacture`) and alters the
  voucher in the same job. The save is refused when the journal as saved is not the engine's own
  working of its inputs, since working it out again would change figures nobody touched
  (`ledgerly-app/tests/s33_stock_alteration.rs`).
- **FIXED (round s34)** a manufacturing journal with additional costs opened for display only. It
  now opens on the stock journal screen with an Additional Cost table between the Source and the
  Destination (mock `stock-journal.alter-mfg-additional`), each row a ledger and an amount as on
  the manufacturing form; Enter on the Source's empty row goes to it and Enter on its empty row on
  to the Destination; Ctrl+D takes a row off. The costs are added to the Effective Cost, so the
  Destination is the engine's, worked out again on saving (`Api::manufacture`), as for a journal
  with a cost allocation (`ledgerly-app/tests/s33_stock_alteration.rs`).
- **FIXED (round s34)** a payment or receipt with two or more lines on its paying side (PY/0305 of
  the sample) opened for display only. The product enters such a voucher in double entry mode, each
  ledger its own Dr or Cr line (Ctrl+H changes the default single entry mode to double entry mode;
  help.tallysolutions.com/record-payment-transactions/, read 2026-12-06), and alters a saved voucher
  like any other (help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06). It
  now opens on the entry screen in double entry mode (mock `payment.alter-double-entry`): every
  line with its Dr or Cr and amount, as a journal is entered, the subtitle saying so; it saves back
  unchanged untouched, and the engine takes it altered (`tests/s32_voucher_alteration.rs`). Every
  voucher of the sample now hands over on Enter. A line saved on a cost-centre ledger without
  centres now opens with its allocation accepted as saved (none), as the engine took it.
- **FIXED (round s34)** Ctrl+H on a new payment or receipt did not switch it to double entry
  mode. It now does (mock `payment.double-entry`; the payment page above): the account line keeps
  its place and takes the other lines' total as its typed amount, every line then its own Dr or Cr,
  the subtitle and key bar saying so. Ctrl+H again goes back to single entry mode when the account
  line is the one line on the paying side, and says why not otherwise
  (`ledgerly-app/tests/s34_double_entry_new.rs`). The page does not say what the product does with a
  voucher of several paying lines on Ctrl+H back; refusing it keeps every typed figure.
  A voucher open for alteration keeps the mode it opened in.
- **FIXED (round s33)** a posted payroll voucher opened for display only. Enter now opens it on
  its own alteration screen (mock `payroll.voucher-alter`): the process, group, period and the
  engine's journal are shown, and the voucher date, the payroll ledger and the narration are
  altered, the fields the payroll auto-fill takes that a stored voucher keeps (the payroll voucher
  help cited in `ledgerly-api` `payroll/vouchers.rs`, read 2026-11-30; alteration mode,
  help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06). The engine works
  the pay out again for the same process, month and employees, leaving the voucher itself out of
  what was posted before it; Ctrl+A sends `AlterVoucher` for the same id and number
  (`Api::payroll_alteration`, `ledgerly-app/tests/s33_payroll_alteration.rs`).
- **DELIBERATE (round s33)** a payroll voucher in alteration does not change its process, month,
  employee group or employees, nor take typed amounts: every figure on it is the engine's, worked
  from the masters, and changing what it pays is a new voucher after cancelling this one. A
  voucher is refused, naming them, when another posted payroll voucher sharing an employee was
  worked from it or it from them (a contribution of the same month, or a later month's salary,
  whose income tax counts the tax deducted before it), and when the engine's pay for its stored
  inputs is not the stored pay (masters, salary details or attendance changed since it was
  posted): altering it would change figures nobody touched. The help does not say what happens to
  processed salary when an earlier voucher is altered.
- **FIXED (round s33)** a voucher with a TDS or TCS line opened for display only. Enter now opens it
  on the entry screen as it was typed (mock `journal.alter-tds`): the product works the tax out on
  a bill when it is saved (help.tallysolutions.com/tally/record-tds-on-expenses/ and
  /tcs-transactions-tally/, read 2026-11-29) and opens a saved voucher in alteration mode
  (help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06), so the duty lines
  saving added are taken out and the party (or a receipt's cash or bank line) is back at the amount
  typed (`Api::tax_at_source_alteration`). The TDS card opens on the draft, and Ctrl+A works the
  tax out again as a new voucher's is (`Api::apply_tax_at_source_altered`). The voucher keeps its
  id, so its own saved amount is left out of the year's earlier sums: the year's total is the
  other bills plus the amount now typed (`ledgerly-app/tests/s33_tds_alteration.rs`, seen failing
  with the voucher counted in its own year; a scrap sale's TCS is taken out and collected again on
  the new amount). A voucher that neither carries the tax nor counts towards a year's total (a
  payment to the party) is altered as any voucher is; the save gate asks what the save does. A voucher whose draft, saved untouched, would not give
  it back exactly (the roles, the party's details or the rules changed since) is refused with that
  reason.
- **DELIBERATE (round s33)** a voucher with TDS or TCS is refused for alteration, naming them, when
  a stat payment covers its tax (the payment and its challan hold the tax as it was), or when a
  later voucher to the same party carries a TDS working, or a TCS working at receipt (that
  voucher's tax counted this one's sum in the year's total and its catch-up). Cancel or alter those
  first. The help pages read do not say what happens to a later bill's deduction when an earlier
  bill is altered; working it out again silently would change a figure nobody touched.
- **FIXED (round s34)** a journal or other accounting voucher stored with an invoice mode (the TDS
  sample's own bills, which its loader saves as accounting invoices) opened for display only. The
  product alters any saved voucher (help.tallysolutions.com/edit-log-for-masters-transactions/, read
  2026-12-06). Such a voucher holds nothing the entry screen does not, so it now opens there (as
  typed when it carries TDS or TCS) and keeps its mode as saved; the sample's JV/0005 saves back
  unchanged (`tests/s33_tds_alteration.rs`). The sample's earlier bills stay display only for the
  round s33 DELIBERATE reasons (a stat payment or a later bill holds their tax). One saved with a
  party, place of supply or reference, invoice details the entry screen does not show, is still
  refused with that reason; no sample voucher has one.
- **FIXED (round s34)** an accounting invoice with TCS (a sale whose TCS card the invoice screen
  shows, `sales-invoice.tcs`) opened for display only: the invoice screen's alteration refused a
  voucher carrying another screen's details, and the TCS working is one. A sale or purchase that
  carries TDS or TCS now opens on the invoice screen as typed (mock `sales-invoice.alter-tcs`),
  from the engine's voucher without the duty lines and working saving added, with the TCS card
  open; the untouched check compares the engine's lines with that voucher, and saving works the
  tax out again, as the entry screen's alteration does (help.tallysolutions.com/tcs-transactions-tally/,
  read 2026-11-29). The scrap sale of 50,000.00 saves back unchanged and, typed down to
  40,000.00, collects 944.00 under the same number (`ledgerly-app/tests/s34_tcs_invoice_alteration.rs`).
  The round s33 DELIBERATE refusals (a stat payment or a later working holds the tax) apply as on
  the entry screen.
- **FIXED (round s33)** a voucher with amounts in a foreign currency opened for display only. Enter
  now opens it on the entry screen with each foreign amount as it is typed on a new voucher, the
  symbol, the amount and the rate (`$500 @ 82`; mock `contra.alter-forex`), on its line and on its
  bills: the product opens a saved voucher in alteration mode
  (help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06), and a foreign
  amount is typed "along with the foreign currency symbol" and its rate
  (help.tallysolutions.com/tally-prime/accounting/currency-in-tallyprime-faq/, read 2026-11-30).
  The saved voucher takes the draft's foreign amounts, moved with their lines and bills to the
  stored order. The untouched draft must give the voucher back exactly, or it opens for display
  saying why (`ledgerly-app/tests/s33_forex_alteration.rs`; the forex sample's CT/0022 and JV/0033
  now also pass the s32 sweep). Bank details stored on a line whose ledger is not a bank account
  are kept as stored, not typed into the draft.
- **DELIBERATE (round s33)** a forex gain or loss adjustment (its foreign amounts are zero at a zero
  rate, worked out by the engine) is not altered line by line: it is entered again in its voucher
  class (`journal.forex-class`), and opens for display saying so.
- **FIXED (round s33)** a voucher with a line allocated to a second cost category opened for display
  only. Enter now opens it on the entry screen with each cost part's category (mock
  `payment.alter-cost-categories`): a category records "parallel allocation"
  (help.tallysolutions.com/cost-categories/, read 2026-12-06) and the allocation selects the Cost
  Category, then the centres and their amounts
  (help.tallysolutions.com/allocate-payments-to-cost-centre/, read 2026-12-06). The popup's Cost
  category box shows the category of the part on the cursor, and a Category column appears when a
  line allocates to more than one; a part keeps its category, a centre is looked up in it, and a
  part typed under another takes the category of the part above. The engine still checks that each
  category's parts add up to the line (`ledgerly-app/tests/s33_cost_category_alteration.rs`).
  Item 1's alteration slices are all built.
- **DELIBERATE** (round s51; FIX from round s33) a voucher with both TDS or TCS and amounts in a foreign currency (a sum to a
  non-resident paid in a foreign currency, which the product deducts on) opens for display only,
  "not built yet": the as-typed opening and the foreign amounts typed back are not combined.
  Round s34 finding: the missing piece is in the engine, not the screen. Its TDS and TCS working
  carries no foreign amounts: taking the duty line off (`strip_duty_lines`) moves the party's rupee
  amount but not its foreign amount, and does not move the positions the foreign amounts are kept
  at, so a voucher "as typed" would show a foreign amount on the wrong line or a party amount that
  is not its foreign amount at its rate. Combining them on the screen before the engine works TDS
  in a foreign currency would risk exactly that, so the voucher stays display only with the reason.
  Still buildable (engine first: the duty line and the party's foreign amount in the currency, then
  the screen), queued. Checked further: the engine refuses to post a voucher whose recorded foreign
  amount is not its line's rupee amount at the rate (`ledgerly-engine` `forex_vouchers.rs`
  `check_entry`), so a party in a foreign currency with TDS taken off its rupee amount is never
  stored; TDS on a sum to a non-resident in a foreign currency, which the product deducts, cannot be
  posted today. That engine gap is the item; the alteration follows it.
  Round s49 finding, before building it: the law fixes the rupee value TDS is worked on for income
  payable in foreign currency to an assessee outside India: "the rate of exchange for calculation
  of the value in rupees shall be the telegraphic transfer buying rate of such currency as on the
  date on which such tax is required to be deducted", the State Bank of India's rate, or the last
  one published (Income-tax Rules, rule 207(1) and (3)(b), incometaxindia.gov.in/w/rule-207-1,
  read 2026-12-07; rule 206 is the general conversion rule). The product's help on TDS for
  non-residents (help.tallysolutions.com/docs/te9rel49/Tax_Deducted_at_Source/TDS_on_Payments_made_to_Non_Residents.htm,
  read 2026-12-07) works in rupees only and says nothing of a foreign amount. The books hold the
  rates of exchange the user keeps (standard, selling, buying) and the rate typed on a line, none of
  which is marked as that bank's telegraphic transfer buying rate on the deduction date; working TDS
  on the voucher's own rate would put a figure on the wrong rate whenever they differ. So the
  engine piece needs that rate first (kept per currency and date, and named as such), then TDS on
  the rupee value at it; how the party's foreign amount then falls is not in the product's docs
  either and needs its own decision. Until then the voucher stays refused, with the reason.
  Round s50: the refusal now comes from the TDS working itself, with rule 207's reason, for any
  voucher holding a foreign amount (`ledgerly-api/tests/s50_tds_forex_guard.rs`); before, TDS was
  applied to the rupee amount with the party's foreign amount left as typed, and only the engine's
  forex check refused the voucher, with a reason about the rate. The product's TDS pages read
  2026-12-07 (help.tallysolutions.com/tds-faq-tally/, /tds-under-37bc/, and a search of its help
  for TDS with a foreign currency) show no worked foreign-currency bill with TDS, so how the party's
  foreign amount falls stays a Ledgerly decision to make (DELIBERATE when built). Plan, in order:
  a TT buying rate kept per currency and date (a new optional field of the rate of exchange: the
  events are CBOR maps, so an absent field keeps old records' bytes), mock first; moving the
  foreign amounts' line positions when TDS lines are taken off (`strip_duty_lines`); TDS on the
  gross foreign amount at the latest TT buying rate on or before the deduction date (refused when
  there is none), the year's earlier forex sums valued the same way; then the posting and screen.
  Round s51 (step 2): when TDS or TCS lines are taken off to be worked again, the voucher's
  foreign amounts now follow their lines' new positions (before, a dollar figure stayed at its old
  position and fell on whatever line moved there); a foreign amount on the TDS or TCS line itself,
  and TCS that changes the rupee amount of a line held in a foreign currency (the buyer's, which
  kept its dollar figure as typed), are refused with their own reason; a re-save with the same TCS
  keeps the line as entered (`ledgerly-api/tests/s51_tcs_forex.rs`, unit tests in
  `ledgerly-api/src/tds/voucher.rs`).
  Round s51 (steps 3 and 4, decided): rule 207 read in full (incometaxindia.gov.in/w/rule-207-1,
  and rule 206 at /w/rule-206-1, both read 2026-12-07 in the browser pane). Sub-rule (2) applies
  the TT buying rate only to income payable to an assessee outside India, or to or by a unit in an
  International Financial Services Centre; sub-rule (1) allows the last published rate where none
  is published on the deduction date, which the books cannot tell apart from a rate the user did
  not type. The deduction could be worked at the kept TT rate, but posting it needs the party's
  foreign amount once tax in rupees comes off it, and neither the rules nor the product's TDS pages
  (read by round s50) give that figure: any posting would invent a foreign balance. So the voucher
  stays refused (DELIBERATE: building it would put a figure without a source in the books), now
  with a reason for each case: a deductee in India (the rule names no rate) and one outside India
  (the rate is kept, the foreign amount's fall is not built)
  (`ledgerly-api/tests/s51_tds_forex_reasons.rs`). The 1962 Rules' rule for vouchers before
  1-4-2026 was not read (incometaxindia.gov.in/w/rule-26 is a different rule); the refusal covers
  those dates too. Reopen when a source for the party's foreign amount after TDS is found.
- **DELIBERATE** (round s50) a rate of exchange also holds a TT buying rate (for TDS), the State
  Bank of India's telegraphic transfer buying rate for the date that rule 207 works TDS at; it is
  Ledgerly's own field beside the product's Std, Selling and Buying Rates
  (help.tallysolutions.com/set-up-forex-rates/, read 2026-11-30), none of which is said to be that
  rate. Typed on the Rates of exchange card (mock `currencies.rates`); a record written before it
  keeps its bytes (`ledgerly-store/tests/s50_tt_rate_compat.rs`, `ledgerly-api/tests/s50_tt_buying_rate.rs`).
  TDS does not read it yet (the FIX line above).
- **FIXED (round s34)** a voucher with a stock line in a foreign currency (an item rate typed with
  the currency symbol, help.tallysolutions.com/create-and-print-a-sales-invoice-with-foreign-currency/)
  opened for display only: the invoice screen's alteration refused any invoice with amounts in a
  foreign currency, and an export invoice also for its shipping bill details. The product alters it
  like any saved voucher (help.tallysolutions.com/edit-log-for-masters-transactions/, read
  2026-12-06). It now opens on the invoice screen (mock `sales-invoice.alter-forex`) with each
  rate as typed (`$10 @ 82`: the rupee rate kept on the line over the rate of exchange), each bill
  in the currency as typed (`$60 @ 82`) and the shipping bill number, date and port code as saved.
  The untouched check refuses a line or bill the draft does not give back exactly
  (`ledgerly-app/tests/s26_item_forex.rs`: ten Widgets at $10 @ 82 save back unchanged, and typed
  down to 8 with bills of $50 and $30 at 82 save $80, 6,560.00, under the same number). An
  accounting invoice with a particular in a foreign currency is not one the screen enters; such a
  voucher, if one were stored, is refused by the untouched check with that reason.
- **FIXED (round s34)** the Cost category box of the popup could not be typed: a new line
  allocated to the company's first category. Sources: help.tallysolutions.com/allocate-payments-to-cost-centre/,
  section "Record Transactions Using Cost Category for Parallel Allocation" (the Cost Category is
  selected, then its centres and amounts), and
  help.tallysolutions.com/docs/te9rel66/Advanced_Features/Advanced_Accounting_Features/C_Catg.htm
  (a transaction allocated "in parallel" to more than one set of cost centres; read 2026-12-06).
  With more than one category the popup now opens on the box (mock `payment.cost-category-pick`):
  it is typed, lists the categories matching what is typed, and Enter takes the highlighted one
  for the part, then goes to its centre; a company with one category opens on the centre as before
  (`ledgerly-app/tests/s34_cost_category_box.rs`).
- **DELIBERATE (round s34)** moving to a second cost category on the same line: no page read gives
  the keystrokes (the two pages above show one category, or say parallel allocation exists). The
  screen uses the flow it already has for stored vouchers: the category is chosen per part, and a
  part with a new category starts that category's group, whose parts the engine checks add up to
  the line. Shift+Enter from a part's centre goes back to the Cost category box for that part. Cost centre classes (the percentage split of
  help.tallysolutions.com/docs/te9rel66/Advanced_Features/Advanced_Accounting_Features/Apportioning_Expenses_to_Multiple_Cost_Centres.htm)
  are their own NOT BUILT line under cost centres.
- **FIXED (round s32)** the bill-wise panel of an alteration listed the open bills as they
  stood, which already counted this voucher's own settlement: a bill the voucher settled in full
  was not listed. The panel now asks for the bills without the voucher being altered
  (`open_bills_without`), so a bill it settled shows what it settled open again, as in a new
  voucher (`ledgerly-engine/tests/e7_bills.rs`, `tests/s32_voucher_alteration.rs`).
- **DELIBERATE** Ctrl+P on the entry screen prints only the voucher this screen saved; unsaved lines get "Save the voucher first with Ctrl+A", a screen that saved nothing says so.
  Printing a voucher opened from a list is the voucher view's Ctrl+P (above).
- **DELIBERATE** Alt+P is not bound: the help page lists it as the Print menu (printer set-up), not as
  print-current (help.tallysolutions.com/print-invoices-reports/, read 2026-11-26).
- **FIXED (round s35)** "Print voucher after saving": the voucher-type option opens the voucher
  printing screen "once it is saved" (help.tallysolutions.com/voucher-types-tally/, read
  2026-12-06). `VoucherType::print_after_save` is stored (off by default; a type stored before reads
  off), Masters alters a voucher type for this option (mock `masters.voucher-type-alter`), and both
  entry screens open the saved voucher's preview after Ctrl+A as Ctrl+P would
  (`tests/s35_print_after_save.rs`, `tests/s35_voucher_type_alter.rs`).
  **FIXED (round s36)** creating a voucher type and editing its numbering in Masters: a new type is
  a Name and "Select type of voucher", and "the new voucher type will inherit all the properties of
  the selected voucher type" (help.tallysolutions.com/voucher-types-tally/, read 2026-12-06), so the
  form copies the selected type (without its imported-file link) and saves it as a new type
  (Alt+C on Voucher types, mock `masters.voucher-type-create`). Alteration edits the abbreviation,
  the Method of voucher numbering (Automatic, Manual, None), and for Automatic the prefix, suffix,
  width of the numerical part and restart; the detail rows hide for Manual and None, which the
  numbering page says have no additional numbering details
  (help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-06; mock
  `masters.voucher-type-alter`, `masters.voucher-type-manual`). Name and type of voucher are fixed
  once the type exists. Tests `tests/s36_voucher_type_create.rs`; the engine keeps rule 46(b) on a
  sales-side type's prefix, suffix and width, and refuses None for a GST company's Sales type: a tax
  invoice is "serially numbered not exceeding sixteen characters" (CGST Rules 2017, rule 46(b), as
  the CBIC sectoral FAQ, Food Processing Q10(vii), states it; read 2026-12-06). Credit and debit
  notes are not held to it here: the rule 53 text could not be read this round (the CBIC rules
  page failed its certificate check, the PDF has no text layer).
  **NOT BUILT** deleting a voucher type: neither page says how a type is deleted or what happens to
  its vouchers, and no other public page found does. Masters keeps refusing it with that reason.
  **FIXED (round s37)** choosing a created type on the entry screens. The product documents the
  choice: "F8 (Sales) > select the POS voucher type" (help.tallysolutions.com/point-of-sale-tally/)
  and "F10 (Other Vouchers) > type or select the Stock Journal voucher class"
  (help.tallysolutions.com/inventory-entry-tally/), both read 2026-12-06. Neither page says when
  the list appears, what F10 lists or in what order, so ours: a kind's key (F8, F5, Alt+F7, ...)
  from Home, the sidebar, the palette or a voucher screen opens the kind's only active type at
  once, as before, and with more than one opens "Select voucher type", the list of them; F10 on a
  voucher screen opens "Other Vouchers", every active type that has an entry screen (Memorandum and
  Reversing Journal have none and are left out); rows in the order the types were created; typing
  narrows the list by name; Enter opens a new voucher of the type in the list's place. A stock
  kind in a company without inventory is refused before the list. Mock
  `voucher-type-pick.sales`, `.other`; tests `tests/s37_voucher_type_pick.rs`.
  **FIXED (round s38)** with security control on, a kind stays in the menus while any of its
  active types may be created by the user's level, and the voucher type list leaves out the types
  the level may not create (`permits::refused`; tests `tests/s38_permits_types.rs`).
  **FIXED (round s37)** Starting Number and Prefill with zero: "Enter the Starting Number as 1, if
  you want a fresh batch"; "enter 4 in this field ... set the next option Prefill with zero to Yes
  to generate the voucher number as 0001" (same page, read 2026-12-06). The first voucher of each
  numbering period takes the Starting Number; with Prefill No the counter is written without
  zeros (the zeros "are not part of the starting number"). A type stored before the options
  existed reads 1 and Yes, as it always numbered. Masters rows; mock `masters.voucher-type-alter`;
  tests `tests/s37_numbering.rs`.
  **FIXED (round s38)** Automatic (Manual Override) and Multi-user Auto: "automate the number for
  vouchers, and manually override the automated number, if required"; "if the voucher is
  auto-numbered as 10, and you want to skip voucher numbers 11 to 20 ... The next voucher number
  that appears prefilled will be 22"; "Skipped voucher numbers can be used whenever you want";
  Multi-user Auto "appears as 1<Auto>" and "1<Auto> will be saved as 1 in the data"
  (help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-07). Masters lists the
  five methods in the page's order, with the numbering rows for all but Manual and None; the
  engine prefills and allocates for both, keeps a typed number unique in its scope, and a
  Multi-user Auto save takes the next free number whatever the screen showed (no "already used"
  refusal). Renumber/Retain is given under Automatic only, so neither renumbers on deletion. Mock
  `journal.manual-override`, `journal.multi-user`; tests `tests/s38_numbering_methods.rs`.
  **DELIBERATE (round s38)** "Prevent creating duplicate Voucher Nos" set to No: the page offers it
  for Manual Override and Manual ("You can enable this option only if you have not recorded any
  transactions using this voucher type"), but every number here stays unique in its type, series
  and period (spec section 5, invariant 7), as with the option on: the cheque register and the
  command line find a voucher by its number, and with two vouchers on one number they would pick
  one of them, a wrong voucher's figures.
  **FIXED (round s38)** the accounting voucher screen's Voucher no. box: Manual has the box and
  the cursor starts on it; Automatic (Manual Override) prefills it with the next number, a typed
  number is saved as typed, an untouched one leaves the number to the engine (so another
  computer's save still gets the "already used" answer), and the box is one Shift+Enter back from
  the first line; Multi-user Auto heads the voucher `33<Auto>` until it is saved. Where the cursor
  starts is our own order (the page gives none). Mock `journal.manual-override`,
  `journal.multi-user`; tests `tests/s38_entry_number.rs`.
  **FIXED (round s39)** the line under the box of an Automatic (Manual Override) voucher, as the
  mock's: "Prefilled 10. A typed number is kept if no other Journal has it; the next one is
  prefilled after the highest used." (test `the_override_box_says_what_was_prefilled_...` in
  `tests/s38_entry_number.rs`).
  **FIXED (round s40)** Automatic (Manual Override) and Multi-user Auto on the item invoice, as on
  the accounting voucher screen and from the same page: a new invoice of an override type has the
  Voucher no. box with the next number prefilled and the line saying so; an untouched box leaves
  the number to the engine, a typed one is saved as typed and the next is prefilled after it; a
  Multi-user Auto invoice is headed `10<Auto>` and has no box; the save question names the typed
  number. The box sits in the head's last row as Manual's already did (the mock puts it beside the
  date). Mock `sales-invoice.manual-override`, `sales-invoice.multi-user`; tests
  `tests/s40_invoice_number.rs`.
  **FIXED (round s40)** Automatic (Manual Override), Multi-user Auto and Manual on the stock
  journal, the stock notes (delivery and receipt notes, rejections, orders) and the physical stock,
  from the same page: the Voucher no. box beside the date for Manual and the override (prefilled
  with the engine's next number and its line), a typed number saved as typed, `N<Auto>` in the
  heading for Multi-user Auto; a note's own tracking or order number follows a typed number.
  Ours: the manufacturing journal (Ctrl+H) has no box, because the engine builds and numbers it
  from its inputs. Mock `stock-journal.manual-override`, `stock-note.manual-override`,
  `physical-stock.manual-override` and their `.multi-user`; tests `tests/s40_stock_number.rs`.
  **NOT BUILT (round s38)** Prefix and Suffix Details by Applicable From date and Restart
  numbering's Applicable From: the page says only "Enter the Applicable From date", "Enter the
  Prefix Details and Suffix Details", "Enter the Starting Number, if you want to restart the
  voucher numbering each month" and "Set the Periodicity, as required" (read 2026-12-07). It does
  not say whether the counter carries on across a prefix change, which periodicities there are,
  or whether a restart period counts from the Applicable From date or the calendar; each changes
  the numbers given. A type's prefix applies from the day it is changed (the allocator counts
  only numbers of the current format), and restart stays Never / each financial year / each month.
  **NOT BUILT (round s38)** "Show unused voucher nos.": "Yes to eliminate the gaps in your voucher
  numbering sequence if you had deleted any voucher earlier", for Automatic and Multi-user Auto
  only (same page). It does not say which unused number a new voucher takes or how one is
  picked.
  **FIXED (round s37)** Renumber Vouchers / Retain Original Voucher No. on deletion: "1, 2, 3 and
  voucher 2 is deleted, the remaining vouchers are renumbered as 1, 2" against "1, 3"
  (help.tallysolutions.com/use-voucher-numbering-methods/, read 2026-12-06). A type stores the
  choice ("When a voucher is deleted" in Masters, automatic numbering only, hidden for the types
  that are never deleted); a new company's types start at Renumber, as the page says for a new
  company or type, and a type stored before the option existed reads Retain, so older books never
  renumber on their own. The engine closes the gap in the deleted voucher's own scope (type,
  series, numbering period), cancelled vouchers included; it refuses the delete, with the reason,
  when a voucher it would renumber is in the locked period or carries a number not written as
  automatic numbering writes it. Bill names taken from a voucher's number when it was saved keep
  that name. A company created before the option, still untouched, keeps taking an import from
  the other program (its seed types read Retain; `w3_tally_import`). Mock
  `masters.voucher-type-alter`; tests `tests/s37_renumber.rs`.
  **NOT BUILT (round s38)** reading a voucher type's Starting Number, Prefill with zero and
  Renumber/Retain from the other program's files: help.tallysolutions.com/sample-xml/,
  /understanding-tally-xml-tags/, /xml-interface/ and
  /developer-reference/integration-capabilities/method-specific-integration/xml/ (all read
  2026-12-07) give no voucher type XML and no numbering tag. Both import paths create a type as
  Manual and keep each voucher's number (`file_import.rs`, `mapping.rs`;
  `s32_import_voucher_types`), so none of the three applies to an imported type today.
  Renumber moves are emitted in counter order (round s38, `e4_numbering`), so each voucher takes
  a number the one before it has just left. Ctrl+Z is Undo field only (shell chrome) and the
  product keeps no undo of a saved change (the save toast line), so undoing a renumbering delete
  does not arise.
  **FIXED (round s102)** Renumber on insertion. Pages read 2026-12-20:
  <https://help.tallysolutions.com/use-voucher-numbering-methods/> (Renumber Vouchers adjusts the
  existing numbers when a voucher is inserted or deleted; Retain Original Voucher No. does not;
  Multi-user Auto does not apply to insertion), <https://help.tallysolutions.com/day-book-tally/>
  (Insert takes the position and number of the voucher it stands before and the later vouchers are
  renumbered; Add goes to the last position of the type on the date; Duplicate keeps the type and
  takes the next number) and <https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>
  (Alt+I, Alt+A, Alt+2). Built: `Command::InsertVoucher` takes the number of the voucher it stands
  before and moves every later voucher of the type, series and restart period up by one, as one
  change in the audit trail. Under Retain the page does not say which number an inserted voucher
  takes; ours takes the next free number and changes no other. It refuses, naming the first
  voucher it would move: a locked period, an e-way bill record, a month marked filed, a number
  another voucher names (a credit note's reference), a number not in the type's form, and a type
  that keeps its numbers (sales side, or Prevent Renumbering). The screen asks, with how many
  vouchers change and the first and last change, before writing. Differences: Alt+I opens only the vouchers the
  entry screen enters (payment, receipt, contra, journal), other kinds say so; the filed-return
  check treats every voucher of a filed month as reported, as the books do not record which the
  return took. Gaps in deletion: closed in round s104 below.
  **FIXED (round s103)** Position and Add. Pages read 2026-12-20:
  <https://help.tallysolutions.com/day-book-tally/> (Insert puts the voucher "in the exact
  chronological order of the voucher type"; Add "gets added to the last position of that voucher
  type for the selected date" and the remaining vouchers of the type are renumbered; a duplicate
  with another date "will take the last voucher number of that particular voucher type of the new
  date"). Built: the Day Book, the registers and the ledger vouchers list the vouchers of one date
  by one rule (`ledgerly_engine::day_order::DayOrder`): vouchers of one type and series are in
  counter order and take back the places those same vouchers held in saved order, so vouchers of
  other types keep their places and an inserted voucher is listed where its number puts it. The
  rule changes no stored data and no figure: only the order rows are shown in and so the running
  balance of a ledger, whose closing balance is the same sum. Alt+A and Alt+2 (the date may be
  changed first) give the voucher the number after the last voucher of its type, series and
  numbering period dated on or before its date, and the later ones move up, asked first as for an
  insertion; with no later voucher nothing moves and nothing is asked. Under Retain, and for a type
  whose numbers never move (sales side, Prevent Renumbering), it takes the next free number: these
  two keys are never refused for that. When a voucher that must move is held (locked, filed,
  e-invoice or e-way bill record, named by another voucher, number not in the type's form), the
  screen says why and asks to save with the next free number or go back. Not changed, because
  stock valuation, FIFO, bill settlement, tax at source and the returns read vouchers in saved
  order and a different order could change a figure; they are not part of the list order. Export
  to file in the product's exchange format keeps saved order too. An ordinary new voucher on an
  earlier date takes the next free number: the pages say nothing about it, so nothing was
  changed. Where numbers are not in date order (a voucher dated on or before the new one has a
  higher number than the place it would take), an add keeps the next free number and says so.
  Not measured: building the order reads every voucher once per report.
  **FIXED (round s104)** Deleting a voucher that renumbers. Page read
  2026-12-20: <https://help.tallysolutions.com/use-voucher-numbering-methods/> (Renumber Vouchers
  closes the gap, 1, 2, 3 with 2 deleted leaves 1, 2; Retain Original Voucher No. leaves 1, 3, and
  a deleted number stays unused; the page links no page on deleting vouchers). Built: a deletion
  that is planned now (`Api::plan` for `Command::DeleteVoucher`, the CLI, the screen) asks the same
  questions an insertion does, through the same `Holds`: a voucher that would change number and
  has an e-invoice or e-way bill record, is in a month marked filed, or is named by its number on
  another voucher of its party stops it, as the period lock already did, with that voucher named.
  The choice is the Retain behaviour for one deletion (`Api::deletion_preview`,
  `Api::delete_voucher(.., keep_numbers, ..)`, `Command::DeleteVoucherKeepingNumbers`): delete it and
  leave every later number as it is (the deleted number stays unused), or go back; the CLI has
  `voucher delete --keep-numbers`. Alt+D says how many vouchers change number, with the first and
  last change, before anything is written, and gives the choice when one is held (a locked later
  voucher and a number not written as the type writes it give it too). Saved events are replayed
  from the log and are never planned again, so a file with an old deletion reads as it did and its
  stored form and hashes are unchanged (`s104_delete`). Mock `day-book.delete-question` and
  `day-book.delete-held`. **DELIBERATE** the voucher being deleted is not stopped by its own
  e-invoice or e-way bill record or by a filed month: the page says nothing of either, so the
  books keep what they did (its number leaves the sequence in any case); the screens that show the
  record are not changed. **NOT DONE** Ctrl+Z does not undo it (as for any saved change).
  The page gives no
  periodicity choices for restart, so only the existing Never / each financial year / each month
  are offered.
  An accounting invoice previews as "not printed" with the print crate's own reason (it has no item
  table to lay out), so its type's option opens that answer.
  When the party already has a bill of a voucher's number, the engine names the new one by the
  voucher's type and number (round s110).
- **DELIBERATE** (round s110) one invoice with taxed and exempt items prints as an invoice-cum-bill
  of supply to an unregistered buyer only (rule 46A); to a registered buyer it is refused, as the
  CBIC FAQ read (question 66) covers sales to consumers only. A cash sale from Rs 50,000 with no
  address is refused (rule 46(e)).
- **DELIBERATE** (round s110) with nothing chosen, an invoice with no IRN prints as "Original for
  recipient" and is signed "Authorised signatory".
- **FIXED (round s111)** the declaration of rule 46(s), an address of delivery that differs from
  the buyer's, and receipt and refund vouchers (rules 50 and 51). **NOT BUILT** an e-way bill JSON
  of its own with a ship-to place (refused by name, for an invoice and a delivery note: whether the
  `to` address is the buyer's or the consignee's, and the field for the ship-to GSTIN, are not
  recorded here, and docs.ewaybillgst.gov.in could not be opened on 2026-12-25), a despatch address
  (none is recorded; an imported one that differs refuses the export), the ship-to trade name
  (optional), a refund voucher for an advance partly invoiced, an advance whose place of supply is
  not known, a delivery challan to a place outside India, with cess or with other charges, and an
  order with ledger lines. The CGST Rules were read as amended to 1 January 2022, with Notification
  14/2022-Central Tax; not every later amendment was checked.
- **FIXED (round s111)** the ship-to details of an e-invoice JSON (`ShipDtls`), also with Part B:
  fields from FORM GST INV-1, A 1.0, tags from <https://help.tallysolutions.com/e-invoice-faq/>
  (not an official page), both read 2026-12-25. The GSTIN or URP is always asked for (GSTN Advisory
  661 as the help pages quote it; the advisory was not read).

## Accessibility, themes, keys

- **DELIBERATE** the divider border (the mock's own `--border` token) is below 3:1 in light and dark.
  A divider only separates rows; each row's text and the field edges (`border_strong`) meet 3:1, and
  `tests/s7_contrast.rs` pins the gap. Darkening it would change the mock's look.
- **DELIBERATE** table rows and keycaps do not grow by the extra hc rule pixel: `T_ROW_HEIGHT` is fixed
  so a row is the same height in every theme and the rule is drawn inside it (a 1 px difference in a
  34 px row; the keycap's 2 px hc border is drawn inside its box too).
- Fixed in s14: egui's own disabled widgets fade to 0.8 instead of 0.5 in hc (7:1 text kept), pinned by
  `tests/s14_hc_disabled.rs`.
- **DELIBERATE** the hc focus ring is 3 px (`theme.rs` `focus_width`); zoom is egui's, per session.
- **DELIBERATE** the keys note keeps the "Keys in use now" line, which is true of the app; the new-tab
  title is "Company setup 2"; the rail stays until it is toggled.
- **DELIBERATE** (round s110) the bar shown while Alt or Ctrl is held lists only the keys that work
  on the screen, not the mock's fixed list.
- **DELIBERATE** (round s110) Post-dated is Ctrl+Shift+T, as Ctrl+T is New tab here, and only a
  payment, receipt or contra takes it (the product: Ctrl+T, help.tallysolutions.com).
- **FIXED (round s111; was OPEN)** a wide table scrolls sideways with Alt+PgDn and Alt+PgUp,
  our own keys (`ledgerly-app/src/ui/sideways.rs`). The message box of a bill sent to a cloud model
  still takes the mouse only.
- **OPEN** (round s111) some notes and messages are still in English under Hindi, most in GST return
  notes, report notes, the audit screen and engine reasons. A table of the engine's reasons was
  begun and not finished.

## Import (`import.*`)

- **NOT VERIFIED (round s110)** the migration check reads a Trial Balance row with both a debit and
  a credit as a group whose ledgers sit on both sides, and compares each column with ours. The
  source is the Trial Balance screenshots of the product's older release
  (help.tallysolutions.com/article/Tally.ERP9/Reports/Display_Financial_Statements/Display_Trial_Balance.htm,
  read 2026-11-21), not an XML export: no page read shows how the export writes such a group. If
  it writes one net figure, the check lists a difference on that group. A row with both sides that
  names one of our ledgers, or nothing of ours, is not compared and says why
  (`ledgerly-tally-bridge`, `reconcile.rs`).
- **DELIBERATE** `import.refused` and `import.failed` say the engine's own text, not the mock's
  invented "Memorandum" and "connection refused" examples; the summary counts are `ImportSummary`'s.
- Fixed in s22: masters and transactions import from an XML file into the open company (Alt+O, the
  palette's "Import masters or vouchers from a file", the import screen's file form), with the
  duplicates choice (Combine Opening Balance, Ignore Duplicates, Modify with New Data) and a summary of
  created, altered, combined, ignored and not imported, every exception listed
  (help.tallysolutions.com/import-data-from-xml-or-json and /import-data-faq, read 2026-11-27).
- Fixed in s22: the "Overwrite voucher when a voucher with same GUID exists" choice is offered for a
  transactions file, default No (the import FAQ, help.tallysolutions.com/import-data-faq/, read
  2026-11-27, describes both settings but states no default; No is the coordinator's brief). With Yes
  the voucher in the books with that GUID is altered in place.
- Fixed in s23: importing a file again no longer doubles its vouchers. S22 posted a voucher whose GUID
  was in the books again under No, reading the FAQ's "a duplicate voucher gets created"; that sentence
  is for "Export & Import of voucher in the same company". For a voucher "Exported from one company &
  imported to another company" the FAQ says "The voucher gets imported once irrespective of whether the
  option is Yes or No" (help.tallysolutions.com/import-data-faq/, read 2026-11-28). Every GUID
  kept in its books came from another company; since round s110 this app exports each voucher with
  an identity taken from its audit record, so its own file is recognised too, in another company
  and in the one it came from. With No the voucher
  in the books is kept and the file's is ignored, with the reason listed. The duplicate-bill refusals a
  second import used to give are gone with it.
- **DELIBERATE** with Yes, a voucher from another company imported again overwrites the one in the
  books (still one voucher); the FAQ gives no separate outcome for Yes across companies.
- Fixed in s22: the file form asks "Take a backup of the company data before importing", Yes or
  No, for both masters and transactions, as the import help page's steps do ("Select Yes to take a
  backup of the company data before importing", help.tallysolutions.com/import-data-from-xml-or-json,
  read 2026-11-27). The page states no default, so the form has none: Import refuses until one is
  chosen. With Yes the company is backed up first and the summary names the backup; if the backup
  fails nothing is imported.
- **DELIBERATE** the backup goes to the company's backup folder (`Backups` beside the company file
  unless Backups and updates names another), with the app's ordinary backup name; the help page does
  not say where the other product puts it. Since s23 a second backup in the same second takes the
  next sequence number in its name, so it never fails or overwrites.
- Re-importing the same file: every voucher is imported once (above); the FAQ's warning that a file
  imported "again and again" duplicates its transactions (help.tallysolutions.com/import-data-faq/,
  read 2026-11-27) is the same-company case. The file form says so under the GUID choice.
  A voucher with no known identity that looks like one already in the books is left out, named, and
  brought in only if the user says so (round s110).
- **FIXED (round s32)** a voucher type in a masters file is created: its behaviour is the type
  its `PARENT` names ("Select type of voucher", help.tallysolutions.com/voucher-types-tally/, read
  2026-12-06; the live pull's rule), it numbers by hand so each voucher keeps the file's number,
  and a transactions file of that type then imports. A type made from one this build does not have
  is an exception naming it; a type the company has by name is ignored
  (`ledgerly-api/tests/s32_import_voucher_types.rs`).
- **DELIBERATE** a voucher whose type is in neither the company nor an imported masters file is
  an exception: the type's behaviour is not in a transactions file, so it is never guessed.
- **DELIBERATE** a created type's numbering is not read from the file (the sample-xml page shows
  no voucher-type master, so the tags are not documented); the import says so as a note.
- Fixed in s22: a ledger created by an import under Sundry Debtors or Sundry Creditors (or a group
  under them) with no ISBILLWISEON keeps balances bill-by-bill, as one created by hand under those
  groups (help.tallysolutions.com/set-up-party-ledger/ and /sample-xml/, read 2026-11-27); an explicit
  ISBILLWISEON wins. Bill allocations on a ledger that is not bill-wise are not imported, with a note
  (the TDL appendix lists BILLALLOCATIONS only for bill-wise ledgers; derived). A bill-wise party line
  with no allocations goes On Account, with a note (receivables-payables-tracking-methods; derived).
- Fixed in s22: a new company starts with the predefined Cash ledger under Cash-in-Hand, reserved
  so it cannot be deleted (help.tallysolutions.com/ledgers-in-tallyprime/, read 2026-11-27). A
  whole-company import into a new company takes the export's own Cash in its place. Company files
  made before s22 have no Cash and are not migrated.
- Fixed in s22: a new company also starts with the predefined Profit & Loss A/c, under Primary
  (`Ledger::group` is `None`; no other ledger may sit there), reserved so it cannot be deleted but
  can be renamed (help.tallysolutions.com/tally-prime/accounting/ledgers-and-groups-in-tallyprime/,
  read 2026-11-27: "grouped under the Primary group", "cannot be deleted but it can be altered",
  takes adjustment journals, carries the previous year's profit or loss as its opening balance,
  shown in the balance sheet under liabilities). The balance sheet adds its closing balance to the
  computed Profit and Loss A/c row; the trial balance lists it as its own line after the primary
  groups when it is not zero; the profit and loss statement leaves it out. The masters list, the
  ledger view, the voucher form's group column and the palette show its group as "Primary".
  A file import matches it by name: "Ignore duplicates" keeps it, "Combine opening balances" adds
  the file's opening (last year's profit) to it, "Modify with new data" takes the file's opening,
  and a voucher that posts to "Profit & Loss A/c" posts to it. A whole-company import keeps the
  export's own Profit & Loss A/c (under Primary, reserved) in place of the new company's, so a
  journal to it imports; an export without one keeps the new company's. Company files made before
  s22 have no Profit & Loss A/c and are not migrated.
- **FIXED (s23; line updated round s32)** a Profit & Loss A/c renamed in the other program: a
  ledger under Primary whose `RESERVEDNAME` attribute is "Profit & Loss A/c" (the export's
  attribute, observed third party; the ledger is "grouped under the Primary group",
  help.tallysolutions.com ledgers-and-groups page, read 2026-11-27) is the predefined ledger
  whatever its name, in a file import (or by the GUID of an earlier import) and in a whole-company
  import (`ledgerly-api/tests/s23_file_import.rs`, `ledgerly-tally-bridge/tests/s23_reserved_names.rs`).
- **DELIBERATE** a ledger under Primary with another name and no reserved name or known GUID is
  still an exception (file import) or refused (LedgerWithoutGroup): nothing in the file says it is
  the Profit & Loss A/c, so which ledger was meant is never guessed.
- **DELIBERATE** the trial balance shows Profit & Loss A/c as a top-level ledger line after the
  primary groups, not inside one, since it is under no group; where the other program places it in
  its own trial balance was not observed.
- Fixed in s22: Alt+O is the keymap's "Import masters or vouchers from a file" in both presets and
  is on the keyboard-map screen under Go anywhere. Bill reading on the purchase form is Ctrl+Alt+O
  (s21, below), so no screen binds Alt+O to anything else.
- Fixed in s22: Enter imports the file, and the key bar says "Enter: Import the file", while the file
  form is where the user works (opened with Alt+O, the path has the keyboard, or a choice or Choose
  file was used last); a field of the one-step form takes Enter back.
- Fixed in s22: the file import's summary and "Error:" lines are in Hindi in the mock (from the
  app's `import.file.*` strings, which `gen-hi.py` now copies into `hi.js`) and in the app; the
  Hindi file states are captured in both. The engine's own reasons stay in English. The Hindi text is
  unsourced (`hi.toml`).
- Fixed in s22: engine messages count lines from 1 ("line 2" is the second line); the line fields
  of the errors stay 0-based.
- Fixed in s22: the bill messages name the ledger ("bill 'INV-1' on ledger 'Debtor A' already
  exists"), and the unbalanced, bill-allocation and over-settle messages print amounts in the app's
  money format (10,000.00), not debug form.
- Fixed in s23: the reserved-group and reserved-ledger messages name the master as the books call
  it ("group 'Customers' is a reserved group and cannot be deleted"); a line on a deleted ledger
  names it from the audit log ("ledger 'Old Supplier' was deleted; choose another ledger"); an id
  that never existed is said in words ("no ledger has id 999"), as is an unknown voucher type.
- Fixed in s23: the balance sheet's note says the Profit and Loss A/c row also holds the balance of
  the Profit & Loss A/c ledger. The Hindi text of the note is unsourced (`hi.toml`).
- Fixed in s23: a ledger under Primary is the predefined Profit & Loss A/c when its reserved name
  says so, whatever it is called (the `RESERVEDNAME` attribute an export writes on the master,
  observed in a third-party capture: blog.ghanshyamdigital.com, "Export Data from Tally Prime
  Using XML", read 2026-11-27), in the pull and in the file import; the file import also matches
  it by the GUID it carries from an earlier import. A renamed reserved group given by the
  attribute is found in the pull too (it was read only from a child element before).
- Fixed in s22: the "Read but not imported" and warning lists of a file import show the object and
  the note in their own columns for every row; a note whose text held ": " was split in the wrong
  place before.
- Fixed in s22: the Hindi mock keeps keycaps as written ("Enter", not translated), as the app does.
- Fixed in s22: Alt+O while the import screen is open goes back to the file form (scrolls to it and
  gives the path the keyboard) instead of opening a second import screen.
- **FIXED** (round s45 check: built, found in the code; was labelled FIX) (s21) bill reading moved from Alt+O to Ctrl+Alt+O in mock and app, so Alt+O is Import on
  every screen, the purchase form included. Checked against
  help.tallysolutions.com/keyboard-shortcuts-tally-prime/ (read 2026-11-27, page updated
  2026-09-24): every Alt+letter is bound on some screen there (Alt+O is the Import menu), and the
  documented Ctrl+Alt letters are B, F, I, N, R, T, U and W, so Ctrl+Alt+O clashes with none.
  Ctrl+Alt+O is also fixed in the purchase form, not in the keymap.
- Names in Indian languages are drawn with their letters joined, on screen (s30, checked by
  `s22_telugu_font.rs`) and on paper.
- Fixed in s23: the file import and the live pull bring in units (simple and compound), stock
  groups, stock items with their openings by godown and batch, godowns under their parents, cost
  categories and centres, party GST and address details, and the stock and cost-centre parts of
  sales and purchase vouchers (help.tallysolutions.com/sample-xml/ and the TDL appendix, read
  2026-11-27). The engine accepts what they bring in; a value it refuses refuses the pull.
- **DELIBERATE** a compound unit is kept under the export's own `NAME` as its symbol, so the items
  that name it resolve; with no `NAME` it is called "<base> of <conversion> <additional>". The
  costing methods read are the names on help.tallysolutions.com/costing-methods/ (read 2026-11-27);
  Average Cost when none is given, as that page says.
- **DELIBERATE** cost-centre allocations and stock lines are stored as amounts without sign, on the
  side of the line they belong to; an allocation or stock line against its line's side is not
  imported, and is listed. Batches, cost categories and cost centres are matched by name.
- **BUILT** (round s111) batch manufacturing and expiry dates, alternate units (when an opening or
  closing quantity shows both units), quantities in two or several units when exact, and stock
  journals. **BUILT** (round s111) a billed quantity that differs from the actual one
  (`ledgerly_model::billed`; <https://help.tallysolutions.com/sales-with-free-items/>, read
  2026-12-25): stock by the actual quantity, amount = billed x rate, e-invoice Qty and FreeQty by
  FORM GST INV-1. **NOT BUILT** (pending, no source) such a line under a tracking number or an
  order, in GSTR-1 Table 12, on an e-way bill, or billed above the actual quantity on an e-invoice:
  each is refused by name. **NOT BUILT** the two columns on the order and note screens, and one
  such line over several godowns on entry. **NOT VERIFIED** last purchase cost takes the amount
  over the actual quantity. **NOT BUILT** (pending) an item line split across ledgers, additional
  costs on an item line, GST taxability other than Taxable, and the stock effect of debit note
  items with no tracking number, orders and physical stock; each is listed where it occurs.
  Openings in batches that equal the ones held are accepted. A file import's "Combine opening
  balance" for a stock item that exists, and "Modify with new data" for one whose opening is in
  batches, are exceptions. The `CATEGORY` field on a cost-centre master was not seen in a sample,
  so it is not read. **NOT VERIFIED** `LEDMAILINGDETAILS.LIST` and `LEDGSTREGDETAILS.LIST` are read
  as dated lists since round s110; their spelling is derived from the help's field names and was
  not seen in an export.
- **FIXED** (round s111) tracking numbers in the import and the pull, by one rule
  (`ledgerly_tally_bridge::tracked`): a note and its invoice under one number move the goods once,
  whatever other party has the same number. A line with several numbers becomes a line for each. An
  invoice whose note is not there moves none and is named. A debit note's number is taken when it
  fits the receipt note. A credit note's number is kept beside it, and the credit note brings its
  goods back itself; when a rejection in of the same party, item and number brings them back too,
  the later of the two is left out, naming both. An invoice at another rate than its receipt note,
  for an item not at average cost, is left out by name. **DELIBERATE** a note and an invoice of one
  party and item with no `TRACKINGNUMBER` on either, not even Not Applicable, may be the same goods
  or not: the invoice is left out and both are named.
- **BUILT** (round s111) a voucher that cannot be taken is left out of a pull and listed; the
  result says NOT COMPLETE. Masters, unreadable replies and changes to locked or relied-on vouchers
  still refuse the whole pull (DELIBERATE, as before).
- Fixed in s23: pulling a company again matches what the export holds to the books by GUID, alters
  what changed, creates what is new and commits nothing when nothing differs, after a backup to the
  `Backups` folder beside the company file. The import screen's one-step import (Enter) pulls
  again when the open books came from a pull, and imports otherwise, and its summary says which. This follows the
  import FAQ's "Overwrite voucher when a voucher with same GUID exists" and "Modify with new data"
  (help.tallysolutions.com/import-data-faq/ and /import-data-from-xml-or-json, read 2026-11-27).
- **DELIBERATE** a pull again overwrites local changes to a master or voucher the export also holds
  ("Modify with new data"); party details the export leaves out keep the books' values. A master or
  voucher the export no longer holds is kept, with a warning, and never deleted. A change to a
  locked voucher, or a new voucher type named like a default type of another kind, refuses the
  whole pull again. Since round s110 a pull again, and an overwrite from a file, keep what no
  export carries (bank dates, input credit marks, due dates, workings) and are refused when they
  change the amounts a bank date or a working rests on. They do not cancel a voucher with an active
  IRN or e-way bill, one whose tax a challan paid, or one matched to the bank.
- Fixed in s23: after a pull the import screen checks the books against the other program's own
  figures, year by year (April to March from the books' start): its trial balance (the "Trial
  Balance" report, help.tallysolutions.com/sample-xml/, read 2026-11-28), and the closing balance of
  each ledger and the closing quantity of each stock item from collections (`$ClosingBalance`, TDL
  appendix), by Alt+R or "Check against the other app" on the one-step card, with its host, port
  and company. The screen lists every figure that differs, with ours, theirs and the difference,
  under the trial balance, balance sheet, profit and loss, party balances and stock; Ctrl+P prints
  every line, matching or not, through the print preview. A field missing from an answer is
  unreadable, never zero. The other program's answers are saved beside the pull's capture.
- **FIXED (round s110; was DELIBERATE)** a later year is compared like the
  first: income and expense ledgers start at nil and Profit & Loss A/c brings the earlier profit
  forward (help.tallysolutions.com/ledgers-and-groups-in-tallyprime/, read 2026-12-21). What the
  other program returns for those ledgers in a later year is assumed, **NOT VERIFIED**.
  **DELIBERATE** when the books hold stock, the later year's trial balance, Profit & Loss A/c and
  Stock-in-Hand ledgers are not compared: the check is not given the stock's value.
- **DELIBERATE** when the other program's ledger closings, added up per primary group, disagree
  with its own trial balance for that group, the ledger sections of that year are not compared:
  its answer is not consistent, so no line of it is trusted.
- Fixed in s23: the check also works out two figures from the books' own reports. The net profit
  (no stock on either side) against the other program's income less expenses, added
  up from its own ledger closings with Profit & Loss A/c left out; and, for each bill-wise ledger
  under Sundry Debtors or Sundry Creditors, its open bills and on-account amounts in the books'
  bills outstanding against its closing balance in the other program. A posting on a party that
  names no bill shows as a difference there. What cannot be worked out for a year (stock held, an
  opening balance on an income or expense ledger, no bill-wise party) is listed with the reason; it
  is not counted as a difference, and the year says it is not complete (round s110).
- **FIXED (round s110; was NOT BUILT)** a party whose opening balance has no
  opening bills here, or with bills in a foreign currency, is listed by name as not compared and
  the other parties are compared; when every party is such, the section is not compared. An opening
  balance on an income or expense ledger leaves the net profit not compared and names the ledger.
- **FIXED (round s111; was NOT BUILT)** the check compares each stock item's closing value, fetched
  as `ClosingValue` (help.tallysolutions.com/line-definition-attributes/, read 2026-12-25). An
  answer without it is said to be not compared. **NOT VERIFIED** the tag `CLOSINGVALUE` and its
  sign.
- **NOT BUILT** bills one by one and GSTR-1 in the check, said on screen and on the printout. The
  help gives a bill's name and date (help.tallysolutions.com/symbols-and-prefixes-in-tdl/, read
  2026-12-25) but no closing balance, and no public source documents the layout of the Bills
  Receivable and Bills Payable exports. GSTR-1: pulled ledgers and vouchers carry no tax
  classification, and the other program exports GSTR-1 as the portal's JSON. The net profit with
  stock needs the opening stock value, which no source says how to fetch, so it is not compared
  either. The closing-balance field's name, its meaning for a period other than the current one,
  whether a collection honours `SVTODATE`, and its sign (debit negative, read as the pull reads a
  master's `OPENINGBALANCE`) are pending observation.
- Fixed in s23: books made from files can be checked too, from the command line: `ledgerly
  check-file <company> --masters <file> --as-of <date>` compares each ledger's closing balance with
  a masters file the other program exported with "Export closing balance as opening balance",
  which writes each closing balance as the opening balance (help.tallysolutions.com/
  export-data-in-tally/ and /export-data-faq/, read 2026-11-28; the option is XML only). It
  compares every asset and liability ledger, prints each one that differs, and exits 1 when one
  does.
- **DELIBERATE** the file check takes the date from the user, and says so: neither the help nor the
  file states the date of the exported closing balances.
- **NOT BUILT** the file check does not compare income and expense ledgers, Profit & Loss A/c or
  stock (they are listed as not compared): the help does not say what the option writes for them
  (looked for again 2026-12-25). The import screen has the same check since round s110, cancelled with Esc; its result has no
  printout (**NOT BUILT**). An exported Trial Balance
  report file is not used: its layout as a file is not documented.
- **FIXED (round s46)** the import screen's step-by-step wizard: choose a company and the check as
  its reconcile step are connected (see the import screen's lines above). Its map step is built too
  (round s46, under Setup).
- **FIXED (round s111; was NOT BUILT)** a debit note with stock lines in the XML import and the live
  pull. **NOT BUILT** goods on a sales ledger of a debit note, and a line with no quantity: refused,
  naming the voucher and item.
- **NOT BUILT** (round s110) a voucher
  tag the import does not know still makes the voucher read-only. An item whose dated GST
  rates include an entry that is not taxable has its rates taken only up to that entry.
- **DELIBERATE** (round s110) two ledgers whose names differ only in capitals are both kept and
  named.
- **NOT VERIFIED** (round s110) a unit's GST code is read from the file, or its absence said, but
  it is not checked against the official list of codes.

## Users, security and the CA workflow (`security.*`, `ca.*`, card s23)

Sources, read 2026-11-27: <https://help.tallysolutions.com/create-company/> (an administrator),
<https://help.tallysolutions.com/docs/te9rel66/Data_Management/security-tally.htm> (Owner and
Data Entry, only active users sign in, back-dated days, cut-off date),
<https://help.tallysolutions.com/security-levels/> ("Basic facilities of", Disallow and Allow
lists), <https://help.tallysolutions.com/data-security-faq/> (the auditor's rights),
<https://help.tallysolutions.com/how-to-manage-mapping-templates-for-importing-data/> and
<https://help.tallysolutions.com/import-data-using-any-excel-file/> (mapping templates, preview).

- **DELIBERATE** the Auditor level is read-only (Disallow Full Access, Allow Display and Print).
  The product's auditor works with the Owner's rights inside its own audit feature; ours is the
  CA's view-only seat, and it is never offered as the product's auditor.
- **DELIBERATE** Data Entry starts with the Owner's facilities and no Disallow list: the help says
  it "has restricted access" but no page read lists which, so none are invented. The administrator
  adds them.
- **DELIBERATE** passwords are hashed with Argon2id (RFC 9106 second recommended option, t=3,
  p=4, 64 MiB) and kept in the store's `meta` table, never in the event log, which records only
  that a password changed. A forgotten password is reset by the administrator; nothing recovers it.
- **DELIBERATE** a secured company opens signed out and reads nothing (books, reports, search,
  home figures, print, GST, exports, saved templates) until a user signs in.
- **FIXED (round s32)** the CLI signs in: `ledgerly --user NAME --password-stdin <command>` reads
  the user's password as one line of standard input and signs in before the command runs (a wrong
  name or password is refused, nothing written). No password goes on the command line, where the
  process list shows it; `--user` without `--password-stdin` is refused. A command refused for want
  of a sign-in says how (`ledgerly-cli/tests/s32_cli_sign_in.rs`).
- **DELIBERATE** the XML export leaves out, and lists, what the S22 import cannot read back yet:
  batches, items in batches or at standard cost, vouchers with inventory lines, cost categories and
  centres, party and bank details and the TDS or TCS role of a ledger, GST details that are not
  taxable at a rate, cost and bank allocations, bill due dates, and a voucher's GST block and
  supply and payment dates (round s79: the place of supply, reference, reference date and
  reverse-charge mark are written and read back; round s80: units, stock groups, godowns, stock
  items and taxable GST details; rounds s78 and s86: the type of a tax ledger). Whether the other
  program itself accepts the files is `pending`: no capture backs the shape.
- **DELIBERATE** read back through the import, a voucher of an automatically numbered type is
  numbered again by the receiving company, except a sales invoice, credit note or debit note, which
  keeps its number when it is free and valid (CGST Rules 46(b) and 53(1A)(c); every changed number
  is listed with both, round s110), and keeps the file's number in `VOUCHERNUMBER`, as the
  import FAQ says (<https://help.tallysolutions.com/import-data-faq/>).
- **DELIBERATE** sheet import: a row with a date, type or number starts a voucher and blank ones
  add lines to it (the help names "Ledger Details from Multiple Rows" but does not describe it);
  amounts are unsigned with a Dr/Cr column, at most two decimals, never rounded; dates are date
  cells or `YYYY-MM-DD`, `DD-MM-YYYY`, `DD/MM/YYYY`; an existing ledger is an exception, not
  altered; templates are saved for this company or, since round s32, for all companies.
- **FIXED** sheet import of groups, stock items (with their opening stock) and inventory vouchers
  (receipt notes, delivery notes, rejections), from a named worksheet; a saved template can be
  deleted, which removes the mapping only.
- **FIXED (round s32)** templates saved for all companies. Save for (Alt+S) picks This company
  (the company file, as before) or All companies: "All Companies: Saves the template in the
  TallyPrime application folder"
  (help.tallysolutions.com/getting-started-with-importing-data-into-tallyprime/, read 2026-12-06).
  Here that is `sheet-templates.json` in the app's settings folder, listed by every company on the
  computer; Alt+D deletes "for either All Companies or This Company" (the mapping templates page,
  read 2026-12-06), whichever Save for names, and loading a template sets Save for to its own
  scope. The two scopes are kept apart, so one name may be in each. Saving and deleting for all
  companies are guarded as a company's template is (signed in; may alter the company settings).
  The file's format is ours, not the product's `.tsf`. Our choice: the import FAQ says the same
  template "can be used by different companies provided the excel file and sheet names are the
  same"; that is read as a condition on using it, not on listing it, so every company lists every
  template saved for all companies (`ledgerly-api/tests/s32_shared_templates.rs`,
  `ledgerly-app/tests/s32_sheet_templates_all.rs`, mock `ca.sheet-all-companies`).
- **DELIBERATE** the integrity certificate prints the verifier's result only (PASS or FAIL,
  events, head hash, checkpoints, events after the last checkpoint, problems, and what a PASS does
  not prove) and no figure from the books, so it needs no sign-in. The checkpoints are inside the
  file, so someone who can write the file can rewrite them too; only a head hash kept elsewhere
  would show that.
- **DELIBERATE** an encrypted company has a recovery key, printed once when the file is
  encrypted, that opens it and sets a new vault password. The FAQ says the product's vault password
  cannot be recovered; without a key a lost password loses the books.
- **DELIBERATE** encryption is one XChaCha20-Poly1305 envelope around the whole database
  (`chacha20poly1305`, audited by NCC Group per its README read 2026-11-27), not `SQLCipher`, which
  would change how SQLite is built. The books are decrypted into memory only, and every save
  rewrites the whole file, so a large company saves more slowly.
- **DELIBERATE** encrypting deletes the plain file and its `-wal` and `-shm` files but does not
  overwrite their disk blocks; a copy can remain on the disk until it is reused.
- **DELIBERATE** two programs cannot write one encrypted file: since round s110 the first holds a
  lock beside it (`.vault-lock`) and the second is told the file is in use. A save is still refused
  when the file changed since it was opened here, and after a failed save every later change is
  refused until the company is opened again. A plain file keeps SQLite's own locking. **NOT
  VERIFIED** the lock over a network folder.
- **FIXED (round s111)** the desktop app opens a company it cannot write for reading only, with a
  banner in English and Hindi; changes are refused with the reason
  (`ledgerly-app/tests/s111_read_only_company.rs`). **NOT VERIFIED** on Windows or a read-only disk.
- **FIXED (round s111)** `ledgerly repair` builds the stored tables again from the log after a
  checked copy, lists every difference first and adds one entry to the log
  (`ledgerly-api/tests/s111_repair.rs`). **DELIBERATE** a damaged log, damaged pages, or tables
  holding entries the log never had are refused; a row that may be newer than the log needs
  `--trust-log`, because a stored row carries nothing that says which of the two is newer.
- **OPEN** (round s111) the entry a repair adds is in the event log and has no screen of its own in
  the app. `ledgerly repair` and `ledgerly post` were stopped by force 131
  times in the middle on a plain file of 300 vouchers (by hand, 2026-12-26): each time the file held
  all of the change or none. **NOT VERIFIED** the same on an encrypted file.
- **FIXED (round s111)** creating a company and posting ledger-line vouchers from the command line
  (`ledgerly-cli/tests/s111_entry_cli.rs`). **NOT BUILT** stock lines, foreign currency, cost
  centres, payroll and reverse charge in that form: refused.
- **FIXED (round s32)** the CLI opens an encrypted file: `--vault-password-stdin` reads the vault
  password as one line of standard input (the first line when `--password-stdin` is given too), and
  `verify` and every company command open the vault with it (`ledgerly-cli/tests/s32_cli_sign_in.rs`).
  Without it they refuse and say the file is encrypted (`tests/w2_cli.rs`).
- **FIXED (round s32)** restore of an encrypted backup: a backup of an encrypted company is
  encrypted too, and restore opens it with the vault password the company had when it was taken,
  or the recovery key, checks its audit chain and writes a byte copy, so the restored file stays
  encrypted with the same password and recovery key; a wrong secret writes nothing. The Backups
  screen asks for it under "Open it with" (mock `backup.restore-encrypted`), and `ledgerly
  restore` reads it with `--vault-password-stdin` or `--recovery-key-stdin`
  (`Api::restore_encrypted_backup`; `ledgerly-store/tests/s23_vault.rs`,
  `ledgerly-api/tests/s32_encrypted_restore.rs`,
  `ledgerly-app/tests/s32_encrypted_restore_screen.rs`, `ledgerly-cli/tests/s32_cli_vault_restore.rs`).
- **FIXED (round s32)** the recovery key on the command line: `--recovery-key-stdin` reads it as
  one line of standard input in place of the vault password (giving both is refused), for
  `verify`, `restore` and every company command; an encrypted file opened with neither says which
  flags open it (`ledgerly-cli/tests/s32_cli_vault_restore.rs`).
- **FIXED** the Users and security screen creates, alters and deactivates users, sets a user's new
  password, changes the signed-in user's own password, edits a level's Disallow and Allow lists,
  back-dated days and cut-off date, switches security off and changes the vault password
  (<https://help.tallysolutions.com/tally-prime/access-control-data-security/manage-users-in-tallyprime/>
  and <https://help.tallysolutions.com/security-levels/>, read 2026-11-28).
- **DELIBERATE** switching security control off is not described by the pages read; it asks first,
  says that anyone opening the file may then read and change everything, and keeps the users and
  levels for when it is switched on again (our own choice).
- **DELIBERATE** the edit log reports name the user of each change (S23); there is no separate
  "who changed what" screen beyond the audit screen's edit log.
- **FIXED** the F3 switch lists every company file in the data folder (`~/Documents/Ledgerly`) and
  the recent ones opened from elsewhere, A to Z, as the product's company selection lists its data
  folder
  (<https://help.tallysolutions.com/tally-prime/set-up-tally-prime/set-up-tallyprime-auto-login-language-multiple-addresses/>,
  read 2026-11-28). An encrypted file shows its file name until it is unlocked.
- **DELIBERATE** opening a company from the switch closes every tab of the previous one.
- **FIXED** the gate, Users and security, Export to XML, spreadsheet import and company switch
  screens are in the translation files; their Hindi is marked `# unsourced` in `hi.toml`.
- **FIXED** the spreadsheet import screen lists the file's worksheets and maps the one named.
- **FIXED** the sheet preview lists every data row, the ones that would go in and the ones that
  would not, with the mapped cells as the sheet holds them and the exception on its row: the help
  calls the step "the preview of what will get imported based on the selected file"
  (<https://help.tallysolutions.com/import-data/import-data-using-any-excel-file/>, read
  2026-11-28). The voucher mapping also offers Bill type and Bill name, which the import reads.
- **DELIBERATE** (sources silent) the pages on security levels and data security
  (<https://help.tallysolutions.com/security-levels/>,
  <https://help.tallysolutions.com/data-security-faq/>, read 2026-11-28) say what a level may do,
  not whether a disallowed entry is hidden, greyed or refused. We hide voucher entry of every
  voucher type the level may not create: the sidebar's Enter rows, the palette, the voucher keys
  and Home's New sale. The API still refuses the save on its own; the read-only banner says what
  the level allows.

## Analysis reports (round s26)

### Ratio Analysis (`ratio-analysis.*`, `ledgerly export analysis ratio-analysis`)

- Built in s26: Ratio Analysis (`ledgerly-reports/src/ratios.rs`), from the Balance Sheet as of the
  report date and the Profit & Loss A/c for the period, as
  help.tallysolutions.com/tally-prime/accounting-financial-reports/ratio-analysis-tally/,
  help.tallysolutions.com/article/te9rel54/Reports/MIS_Reports/Principal_Ratios.htm and
  help.tallysolutions.com/ratio-analysis-tally/ (read 2026-11-30). Principal Groups: Working
  Capital, Cash-in-Hand, Bank Accounts, Bank OD A/c, Sundry Debtors and Creditors (due till
  today), Sales and Purchase Accounts, Stock-in-Hand, Nett Profit, Wkg. Capital Turnover and
  Inventory Turnover. Principal Ratios: Current, Quick, Debt/Equity, Gross Profit %, Nett Profit
  %, Recv. Turnover in days, Return on Investment % and Return on Wkg. Capital %. The explanation
  column is shown (the page's default). Group rows drill to the group; the statement ratios drill
  to the Balance Sheet or the Profit & Loss A/c. A ratio with a zero divisor is "not supported",
  never zero.
- **DELIBERATE** ratios, percentages and days are rounded to two places, half away from zero: no
  page read gives the places shown. Total turnover is the Sales Accounts (the te9 page's
  Operating Cost % names "Sales Accounts" as its base). Recv. Turnover counts both ends of the
  period.
- **NOT BUILT** Operating Cost %: the pages give it "as percentage of Sales Accounts" but no page
  read defines operating cost, so the row is "not supported".
  Read again 2026-12-25: "the percentage of operating cost with respect to the total turnover";
  still no definition of operating cost.
- **DELIBERATE** Show Vertical Analysis (read 2026-12-25: the principal groups and ratios one under
  the other in place of side by side) is how our report is always laid out; the side by side view is
  not offered.
- **NOT BUILT** the Recv. Turnover drill to the Payment Performance of Debtors. The page (read
  2026-12-25) gives the party's turnover in days and, for each paid invoice, when it was paid, how
  long it was due and the delay, but not how the "average performance" is averaged (by invoice or by
  amount), how an invoice paid in parts counts, or the columns of the group screen.

### Schedule III, Division I (round s26)

- **FIXED (round s111)** the Schedule III (Division I) Balance Sheet and Statement of Profit and
  Loss (`ledgerly-reports/src/schedule3.rs`). The form is read in India Code's copy of the Act, "As
  on the 1st September, 2026" (item 123456789/496128 of indiacode.gov.in, the site
  www.indiacode.nic.in now sends to; read 2026-12-25), which has the changes of G.S.R. 207(E) of 24
  March 2021; the notification was read there too (item 123456789/508878). Every group, ledger and
  stock group is Unmapped until the user chooses its head (Schedule III heads), and while an amount
  has none the report lists it by name and amount and shows no line of the statement.
- **DELIBERATE** settled by the Schedule and not asked: the profit and loss balance is in Reserves
  and surplus, and stock is Inventories. Trade payables can be divided by each supplier's MSME
  entry; an entry that disagrees with the head chosen holds the statement back.
- **DELIBERATE** line XI is worked as IX less X. The Schedule prints "(VII-VIII)" beside it, which
  is line IX, before tax. Division II prints the same beside the same words, where VIII is the tax
  expense. A note on the report says so, and a test holds line XV to our profit and to the movement
  of the Surplus (`ledgerly-api/tests/s111_agree_schedule3.rs`).
- **NOT BUILT** the rounding of General Instruction 4 (figures are in rupees and paise: no rule says
  how rounded lines are made to agree with their total), earnings per share (the number of shares is
  not in the books; shown as "Not given"), the notes to accounts with their sub-classification (C2
  and C3) and the PDF print layout.

### Cash Flow (`cash-flow.*`, `ledgerly export analysis cash-flow | cash-flow-summary`)

- Built in s26: Cash Flow (`ledgerly-reports/src/cash_flow.rs`), one row per month of the period
  with Inflow, Outflow and Nett Flow and their totals, and the Cash Flow Summary a month opens,
  as help.tallysolutions.com/tally-prime/accounting-financial-reports/cash-flow-and-projection-report-tally/
  and help.tallysolutions.com/article/Tally.ERP9/Reports/MIS_Reports/Cash_Flow_in_Tally.ERP.htm
  (read 2026-11-30): cash is "cash and bank balances" (every ledger under Cash-in-Hand, Bank
  Accounts or Bank OD A/c); the Nett Flow is negative when outflow is more.
- **DELIBERATE** how a voucher splits into inflow and outflow (no page read says): each line of
  a voucher that touches cash, other than its cash lines, is one flow of its primary group, a
  credit coming in and a debit going out. A transfer between cash and bank accounts is neither.
  So the Nett Flow is the change in the cash and bank balances. The summary lists primary groups
  by name, and a group row opens nothing (the pages do not say what it opens).
- **FIXED (round s111)** the Cash Flow Projection (`ledgerly-reports/src/cash_flow_projection.rs`),
  read again on 2026-12-25: it runs from the last entry to the end of the financial year by month, a
  bill is in the month of its due date (the page drills to "the party details, due dates"), and
  overdue bills and the cash account are left out unless asked for. **DELIBERATE** a bill owed to
  the company is a receivable and one it owes a payable, whichever group the party is in; a month
  opens with the Nett Balance of the one before; bills with no due date, amounts on account and
  bills due after the year are in no month and are stated in a note with their amounts.
- **NOT BUILT** in the projection: overdraft limits, scenarios, and weekly, fortnightly or quarterly
  columns.
- **NOT BUILT** the voucher types the page says the Cash Flow Summary also shows: it names them
  but not their columns. The summary shows the groups only.
  Read again 2026-12-25: the page still only names them.

### Funds Flow (`funds-flow.*`, `ledgerly export analysis funds-flow | funds-flow-summary`)

- Built in s26: Funds Flow (`ledgerly-reports/src/funds_flow.rs`), one row per month with the
  working capital before and after it and the Funds Flow (blank when nothing moved, negative
  when applications are more), and the Funds Flow Summary of Sources and Applications a month
  opens, as help.tallysolutions.com/tally-prime/accounting-financial-reports/funds-flow-report-tally/
  (read 2026-11-30). Working capital is Current Assets less Current Liabilities (the Ratio
  Analysis page), read from the Balance Sheet on each date, or from the opening balances before
  the books begin.
- **DELIBERATE** the summary's lines (the page names Nett Profit or Nett Loss and the assets and
  liabilities that moved the funds, but lists none): every primary balance sheet group other
  than the two working capital groups, a decrease of its debit balance a source and an increase
  an application, from the balance sheet equation. The summary must balance to the change in
  working capital or it is "not supported", never balanced by a made-up line. It is also not
  supported when the Profit & Loss A/c of the month is (a Stock-in-Hand ledger states the stock
  on the books' first day only, so a month after the first has no opening stock). Round s100: with
  closing values entered on the ledger, each month end's Balance Sheet and the month's Profit &
  Loss A/c take the value entered for that date (`ledgerly_reports::hand_stock`), so a month
  balances; a month end with no value is refused, naming the ledger and the date.
- **FIXED (checked in round s111)** the Nett Profit drills "till you reach the exact transactions"
  (read 2026-12-25): it opens the Profit & Loss A/c of the month, a group its ledgers and a ledger
  its vouchers, all of that month (`ledgerly-api/tests/s111_cash_projection.rs`).

### Budgets and the Budget Variance (`budgets.*`, `budget-variance.default`, `budget-columns.*`, `ledgerly budget`, `ledgerly export budget-variance`)

Sources, read 2026-11-30:
- help.tallysolutions.com/tally-prime/financial-controlling/budgets-tally/ (a budget is a Name,
  Under and a Period of Budget; groups and ledgers are budgeted On Closing Balance or On Nett
  Transactions);
- help.tallysolutions.com/article/te9rel61/Advanced_Features/Advanced_Accounting_Features/Creating_Budgets_for_Cost_Centres.htm
  (a cost centre's budget is on Expenses, Income or Closing Balance);
- help.tallysolutions.com/article/te9rel62/Advanced_Features/Advanced_Accounting_Features/Viewing_Budget_Variance.htm
  (the variance is shown from the Trial Balance, the Group Summary and the Monthly Summary);
- help.tallysolutions.com/budgets/ (last updated 2026-11-19, read 2026-11-30: "Open Trial Balance >
  F10 (Budget Variance) and select the budget from the List of Budgets", and the Trial Balance
  shows Budget, Actuals and Budget Variance columns), with its
  screenshot `wp-content/uploads/2020/08/trial-balance-budget.gif`, seen in the built-in browser.
  The screenshot shows the budget only on the budgeted row and the closing balance in Actuals on
  every row;
- help.tallysolutions.com/docs/te9rel61/Advanced_Features/Advanced_Accounting_Features/Viewing_Budget_Variance.htm
  (the variance can be viewed from the Trial Balance and the Group Summary; Corporate Budget -
  Actuals = Corporate Budget Variance);
- help.tallysolutions.com/docs/te9rel64/Advanced_Features/Advanced_Accounting_Features/Viewing_Budget_Variance.htm
  (an older release, where the key is Ctrl+B: Budget Variance "is active if the option Maintain
  budgets and controls is enabled" and a budget has been created). help.tallysolutions.com/trial-balance-tally/
  names no F10 key on the Trial Balance; no page gives F10 there any other use.

What is built and where:
- Built in s26: budget masters kept in the company file as audited setting changes under
  `budget.masters`. The API is `Api::add_budget`, `set_budget_line` and `remove_budget`. It
  refuses:
  - an empty or duplicate name;
  - an Under that names no budget;
  - a master that does not exist;
  - a negative amount;
  - removing a budget that another budget is under.
- The Budget Variance (`ledgerly-reports/src/budgets.rs`) shows each line's Type of Budget,
  Budget, Actuals and Budget Variance. The variance is Budget - Actuals on the budget's side, so a
  negative variance means the budget is exceeded. A group's actual is the sum of its ledgers and
  sub-groups.
- It is reached from the Budgets screen (palette, "Budgets"; Enter on a budget) and from
  `ledgerly export budget-variance`.
- Built in s26: the Trial Balance and the Group Summary with a budget's Budget, Actuals and Budget
  Variance columns (`ledgerly-reports/src/budget_columns.rs`, from help.tallysolutions.com/budgets/
  and te9rel61 above). F10 on the Trial Balance (its "Budget Variance" button) opens the List of
  Budgets (`screens/budgets/pick.rs`); Enter on a budget opens the Trial Balance with its columns
  for the Trial Balance's own period and date, as the screenshot keeps the report's date. T on a
  budget in the Budgets screen opens it for the Period of Budget. A group row opens that group's
  summary with the same budget. Where the report's period is not the budget's, a line the period
  rules cannot measure has Budget and Variance `Unsupported` and Actuals the report's own figure,
  with a note. `ledgerly export budget-variance`
  writes them with `--trial-balance` or `--group NAME`. On a budgeted row Actuals is the figure
  the line's Type of Budget measures; on any other row it is the report's closing balance.

**DELIBERATE** choices:
- F10 on the Trial Balance no longer opens the Profit & Loss A/c: that binding came from the mock
  (S12) with no source, and the help gives F10 there to Budget Variance. The Profit & Loss A/c is
  opened from Home, the sidebar and the palette.
- With no budget, F10 still opens the List of Budgets, which says there is none and where one is
  made. The older page above says the option is inactive then; the key stays live so the reason
  is shown, not a dead key.
- A line set again on the same group or ledger replaces the earlier one, which follows the help's
  one budget per master per budget. On a cost centre it replaces the earlier one only for the
  same figure.

**NOT BUILT**, each because no page gives the rule:
- **Spreading a budget over another period.** A Nett Transactions line is computed only for its
  own Period of Budget. Over any other period, and over monthly or comparative columns, it is
  `Unsupported`, because no page says how a budget is spread across part of its period. A Closing
  Balance line is computed for any date inside its period. The budgets/ screenshot shows a budget
  of 166.67 for a report "For 1-Apr-23", which suggests some spreading, but the page gives neither
  the budget's amount nor its period, so no rule can be taken from it.
- **Cost-centre actuals.** These are `Unsupported`. The cost-centre page names the figures but
  not how Expenses and Income are taken from the allocations (te9rel61, above).
- **Budget columns in the Balance Sheet and Profit & Loss A/c.** No page found names them.
  Checked 2026-11-30: help.tallysolutions.com/budgets/,
  help.tallysolutions.com/tally-prime/financial-controlling/budgets-tally/,
  help.tallysolutions.com/docs/te9rel61/Advanced_Features/Advanced_Accounting_Features/Viewing_Budget_Variance.htm,
  help.tallysolutions.com/docs/te9rel52/Advanced_Features/Advanced_Accounting_Features/Viewing_Budget_Variance.htm,
  help.tallysolutions.com/tally-prime/financial-controlling/scenarios-tally/ (column variance there
  is for scenarios, not budgets), and a site search of help.tallysolutions.com.
- **Budget columns in the Monthly Summary.** te9rel61 names it but gives no steps or columns.
- **Cost centres in the budget columns.** help.tallysolutions.com/budgets/ says only "Similarly,
  you can also view budget variance for Cost Centres". Neither that page, te9rel52 nor te9rel61
  (Creating_Budgets_for_Cost_Centres.htm) says which figure a cost centre's budget is compared with.
- **In the budget columns:**
  - A group with budgets only under it has its Budget and Variance `Unsupported`, because no page
    says whether those budgets are added up.
  - The Profit & Loss A/c and the difference in opening balances have Budget and Variance
    `Unsupported`. The screenshot shows figures there that no page explains.
  - The columns are not totalled, because the screenshot's totals include those figures.
  - The percentage the screenshot shows beside Actuals is left out, because no page says how it
    is rounded.
- **Filters on the variance.** Since round s110 the actuals can be under the scenario asked for
  and a ledger or group filter is taken; a voucher type or item filter, and any filter on budget
  columns, are refused with the reason.

## Captures with no real cause

- **DELIBERATE** `gst.gstr1-unsupported`, `gst.gstr1-failed`, `audit.failed`, `profit-and-loss.print-error`
  are not captured: the sample books never make the engine refuse; inventing a failure would be a
  wrong picture. Round s31 looked for a real cause of each:
  - `gst.gstr1-unsupported`: the engine refuses GSTR-1 for a period that is not a month or a
    quarter, a company without GST, a composition registration and several registrations. The
    screen asks only for a month and opens only with GST on. Since round s110 it shows one GSTIN of
    several at a time; only when one of them is under composition is the screen itself refused
    before the engine is asked (`shell::navigate::gst_screen`).
  - `gst.gstr1-failed`: the engine fails only on a voucher naming a master that is not in the
    books or a malformed rule pack, which the books and the shipped pack cannot hold.
  - `audit.failed`: the mock's cause, the file open elsewhere, cannot stop a read: company files
    are in WAL mode, where another program cannot take the lock while this one has the file open
    (tried 2026-12-05 with a second connection asking for an exclusive lock: refused, "database is
    locked"), and readers are never blocked by a writer.
  - `profit-and-loss.print-error`: the PDF is made from the engine's report in memory; no input
    the sample can give makes it fail.
- **DELIBERATE** the open-company busy line ("Working on the company file...", `shell/welcome.rs`) has
  no mock state; the masters balance hint is hover text because the mock shows dashes.

## Real launch path (cold start, `s15-cold-start-sheet.png`)

Seen in the release binary under a nested X server with an empty config and data directory.

- **DELIBERATE** the title bar shows today's date and "AI off" on a cold start; the fixture
  captures pin the date to 21 Nov 2026. A company file stored with the Local tier by an older build
  opens and shows AI off (`release::effective_tier`).
- **DELIBERATE** the key bar drops the hint that does not fit before it would overlap the right-hand
  hint ("Enter Open" on Home at 1280 points; the mock shows it). The mock's bar is wider than the
  app's text at that size; overlapping text would be worse than a missing hint.
- **FIXED** the first company is created in `~/Documents/Ledgerly`, which did not exist on a new
  machine (Finish failed with "No such file or directory"); the folder is now created first.
- **FIXED** the bill-wise popup on Payment did not take the keyboard when the open bills arrived after
  the popup opened.
- **gap: no in-app print preview or configuration.** TallyPrime's flow is Ctrl+P (Current),
  then C (configure), I (preview), P (print), as read on "How to Print Invoices/Reports in
  TallyPrime" (help.tallysolutions.com/print-invoices-reports/, read 2026-11-24, last updated
  2026-11-20). The mock has no print state. Ours saves a PDF to a file chosen in a save dialog,
  and an "Open PDF" button then opens it in the system's PDF viewer (xdg-open, open or start).
  That viewer is the preview until an in-app preview exists.
- **gap closed (round s49): printing to a device** from the print preview (Printer row, P), on
  Linux and macOS through CUPS; see the print section above. Windows still saves the PDF only.
- **gap: some reports cannot be printed.** Trial balance, balance sheet, profit and loss, day book
  and ledger vouchers print (`Api::print_report`, `ledgerly-print::pdf::render_report`). Other
  reports (group summary, registers, outstanding, stock summary, audit) say "not supported" with
  the reason; CSV and XLSX export remain.
- **gap: some vouchers do not print.** Receipt notes, rejections, stock and manufacturing
  journals, physical stock, memorandums and reversing journals, and an invoice with no GST block,
  say "not supported" with the reason (delivery notes and orders print since round s110).
  Reasons come from the print
  crate (`PrintError::Unsupported`), never a blank page.
- **by design: the UPI QR prints only when the company has a UPI address** (set on the e-Invoice
  screen's settings or with `ledgerly edoc upi-address`); with none, the invoice prints without it.
- **Printed text** is Helvetica for plain ASCII. A line with any other character (a name in Hindi,
  Marathi or Telugu, an accented letter, the rupee sign) is shaped and drawn with the app's Noto
  fonts, embedded in the PDF (round s30). A character none of them has is refused by name, never
  replaced.
- **by design: Ctrl+P is not on the key bars.** The mock's report key bars (index.html:1634)
  and the voucher screen have no Print key, so neither shows Ctrl+P. The key map lists
  "Print" under Reports (index.html:1839; `keymap_map::layout`), and Ctrl+P prints the open
  report or voucher.

## Hindi UI (card s18, 2026-11-26)

Hindi (`hi`) is set per user from the palette's Language row, applies at once and is kept for the
next start (round s110). Every
user-visible string of every current screen and state goes through `assets/i18n/{en,hi}.toml`:
a keyed string (`t`, `tf`) or, for static labels, `lit("English")`, which finds the English phrase
in `en.toml` and returns the Hindi. Figures, dates and Indian digit grouping come from the
formatters as before; month and weekday words come from the `format.*` keys.

Guards (all in `crates/ledgerly-app/tests/`):

- `i18n_hindi_screens.rs` draws every screen the palette can open (reports, bank ledgers, GST,
  masters, import, review, ask, AI, setup, keyboard map) and walks the real shell (home, palette,
  F8/F9/F5/F6 vouchers, balance sheet, day book, print preview, GST, masters, create ledger) with the
  language set to Hindi. It fails on any Latin word that is not data, a kept abbreviation or a listed
  engine text.
- `i18n_lit_phrases.rs` fails when a `lit("...")` phrase has no `en.toml` entry, or a `t`/`tf` key
  does not exist.
- `i18n.rs` keeps the key parity of the two files.

Open, with the reason:

- **gap: Hindi terms are mostly unsourced.** NACIN's administrative glossary and the CBIC Hindi
  page labels settle about twenty words; the official Hindi CGST Act, the CBIC lexicon and the RBI
  shabdavali could not be read (403, a registration gate, a human-verification page) and Tally has no
  Hindi UI. The rest are marked `# unsourced` or `# s18: see glossary` in `hi.toml` and need a Hindi
  speaking accountant's review (the header lists what was read and when).
- **gap: PDF bodies are English.** The print crate's fonts are Latin only, so printed pages and the
  page the preview draws stay English; the preview's own controls are Hindi.
- **gap: Dr and Cr, GST, GSTIN, GSTR, ITC, IMS, PAN stay Latin** as the books and the portal write them.
- **gap: engine text stays English.** Engine and validation reasons, GSTR table names and engine
  notes under reports, state names (the core GST code list) and engine report column labels that the
  generic view cannot match by identity. Spec section 7: the engine's words are not translated here.
- **gap: user data is not translated.** Ledger, group and voucher type names the user types, bank
  narrations, units and party names. Standard names the product ships (Sales, Purchase, Credit note)
  are translated when they match `en.toml`.
- **gap: native dialog filter names stay English** (the file chooser is the system's).
- **gap: text computed once keeps its language.** Worker lines (GST agreement text, bank match
  reasons) and `return_label` are built when the worker answers; changing language while one is on
  screen shows the old language until the screen reloads.
- **gap: the mock translates whole labels only.** `design/mock-v2/hi.js` is generated from the app's
  own files (`gen-hi.py`) and replaces whole text nodes and dates of a `lang=hi` state; sentences the
  mock words differently from the app stay English in the mock. The `hi.*` mock states exist to
  compare Devanagari widths and wrapping, not copy.
- **gap: Hindi captures cover eight states** (home, sales invoice, its print preview, masters,
  balance sheet, GSTR-1, bank reconciliation, setup welcome). Other screens are covered by the
  guard test, not by captures.
- **OPEN** (round s110) the Hindi words added in this round have no source, the one for e-invoice
  among them.

## e-Invoice and e-way bill (`balance-sheet.voucher-irn-*`, `ledgerly edoc`, card s23)

- **DELIBERATE** an invoice altered after its IRN is flagged "Voucher Information Mismatch with QR
  Code" on the e-Invoice card and in the e-invoice report, not locked. The accounting product lets
  the alteration through and lists it under that section
  (<https://help.tallysolutions.com/how-to-view-e-invoice-report/>, read 2026-11-27).
- **DELIBERATE** the signed QR code is checked field by field against the invoice's e-invoice JSON
  (seller and buyer GSTIN, number, type, date, value, item count); its RS256 signature is not
  verified, because the IRP's public key is not shipped. `MainHsnCode` is not compared.
- **DELIBERATE** the e-invoicing applicable-from date and the UPI address are altered on the
  e-Invoice screen's settings card (Ctrl+Enter, `einvoice.settings`) and with `ledgerly edoc
  applicable-from` / `upi-address`, not in company setup (the accounting product keeps them in the
  company's GST details; Ledgerly's company setup has no GST details page).
- **DELIBERATE** the e-Invoice card's forms open on Ledgerly's own keys: Alt+S types in an IRN,
  Alt+Q cancels the IRN, Alt+B gives Part B, Alt+J cancels and Alt+V extends the e-way bill; the
  e-Invoice screen records the bulk result on Ctrl+O and alters its settings on Ctrl+Enter. The
  accounting product reaches these from its e-invoice report's and voucher's own buttons; its key
  letters are not copied.
- The e-invoice report (the e-Invoice screen and `ledgerly edoc report`) has six sections:
  Missing/Invalid Information, Pending, Exported (round s111), Mismatch, IRN Generated and IRN
  Cancelled. **NOT BUILT** Uncertain, Rejected and User-Excluded: Ledgerly records no upload
  attempt or exclusion.
- **BUILT, PARTLY REFUSED** (round s107) debit note (DBN) e-invoice
  JSON for a debit note raised on a customer (`customer_debit_note`): document type `DBN`, the
  invoice it raises (found as GSTR-1 finds it: party, number in any case, and the reference date
  when given; no match, a date that is not the saved invoice's, or a number of two years with no
  date is refused, round s110) in `RefDtls.PrecDocDtls`, positive amounts,
  the same turnover-date, B2B and buyer rules as an invoice, IRN import (one answer, a bulk row of
  type DBN, the QR code checked on `DocTyp`), the stored QR and Ack on the print, the cancel
  request within 24 hours, the e-invoice report's DBN rows and bulk export, the card on the saved
  note, and `ledgerly edoc einvoice --debit-note`. Sources read 2026-12-21: the NIC schema page
  <https://einv-apisandbox.nic.in/version1.03/generate-irn.html> (type list INV, CRN, DBN;
  `PrecDocDtls` `InvNo` and `InvDt` "if any", no count; item tax of a credit or debit note not
  checked against rate and taxable value; amounts and `Qty` at least 0; "Quantity and Unit Quantity
  Code are mandatory for Goods and optional for Services"; the gross amount against quantity times
  price check withdrawn; `UnitPrice` required) and the cancel page
  <https://einv-apisandbox.nic.in/version1.03/cancel-irn.html> (24 hours; not with an active e-way
  bill; "Each item should have valid Unit Quantity Code ... in case of goods"). The price-rise
  line (no quantity, no rate) of a SERVICE is written with no `Qty` and `Unit`, `UnitPrice` 0 and
  `TotAmt` equal to the taxable value; one of GOODS with `Qty` 0 (the schema's minimum), the
  unit's code in `Unit`, `UnitPrice` 0 and the same `TotAmt` (the format check of `TotAmt` against
  `Qty` x `UnitPrice` is skipped for a debit note line with both zero and kept everywhere else); a
  goods unit with no code is refused. A note GSTR-1 leaves out is refused with GSTR-1's reason
  (round s110). A quantity on the note is refused when it is saved (a price
  rise moves no stock). **BUILT** (round s111) notes on exports, SEZ supplies and deemed exports.
  **NOT BUILT, REFUSED naming the note** a reverse-charge, e-commerce operator, exempt, nil-rated,
  non-GST or advance line, and an e-way bill (no goods move). A debit note to a supplier is still refused as
  the purchase-side document. **NOT VERIFIED** the portal's own acceptance of a line with
  no quantity (service) or quantity 0 (goods) and unit price 0, which was not observed; **NOT READ** the portal FAQ page on credit and debit notes (the
  addresses tried answered 404), the reporting time limit for notes, and the product's help page
  on a debit note's e-invoice (none found). The e-invoice report's subtitle names debit notes.
- **DELIBERATE** export and SEZ e-invoices take their supply type from voucher tax's line
  classification and the IGST Act s.16(3) choice (`gst_supply_option`): EXPWP, EXPWOP, SEZWP,
  SEZWOP; a voucher whose lines classify differently is refused. A direct export's buyer is URP
  with state, place of supply 96 and PIN 999999 (schema validation 21; the product's export page,
  <https://help.tallysolutions.com/how-to-generate-e-invoices-for-export-transactions-tallyhelp/>,
  read 2026-11-28). `ExpDtls` carries the shipping bill number, date and port only all together, as
  that page says, and the country code from the party; `RefClm` is not written (the page has Claim refund
  set to No) and `ForCur` and `TotInvValFc` are not written (the books hold no foreign currency).
- Built in s23: a sale to an overseas party asks the export details in the sales voucher head:
  shipping bill number, shipping bill date and port code, each optional, written to the voucher's
  `extra` keys the e-invoice reads (`export_shipping_bill_no`, `export_shipping_bill_date` as
  yyyy-mm-dd, `export_port_code`), as the product's export e-invoice page lists them
  (help.tallysolutions.com/generate-e-invoices-for-export-transactions/, read 2026-11-29). The place
  of supply is not asked for an export and shows "Outside India". The country comes from the
  party's details, as that page says: the party ledger's Country is picked from a list of names,
  the e-invoice system's Country Codes master (250 rows, transcribed in `ledgerly-model`
  country.rs from einvoice1.gst.gov.in/Others/MasterCodes, read 2026-11-29 and checked against
  the page by SHA-256), and the e-invoice sends the name's code as `CntCode`. A Country the list
  does not hold (older data, an import) has no code and sends no `CntCode` (optional in the
  schema); the form refuses to save it (`ledgerly-model/tests/s23_country.rs`,
  `ledgerly-api/tests/s23_einvoice_exports.rs`, `ledgerly-app/tests/u6_masters.rs`, mock
  `masters.overseas-party`). An `export_country_code` key from imported data is still read first.
  The sample's parties now carry the listed name "India" instead of an empty Country.
- **FIXED (round s32)** the port code's length: the GSTR-1 data capture page
  (help.tallysolutions.com/tally-prime/gstr-1/india-gst-data-capturing-in-gstr-1-e-return-tally/,
  read 2026-12-06) shows "the Port Code of 6 characters" and says the offline tool gives a
  validation error for a longer one. Enter on a longer code stays on the field and says how many
  characters it has, the voucher build refuses it, and the GSTR-1 JSON refuses one from older data
  or an import, naming the field (`ledgerly-app/tests/s23_export_invoice_screen.rs`,
  `ledgerly-gst-formats/tests/f1_gstr1_json.rs`, mock `sales-invoice.export-port-error`). A shorter
  code is taken: the page names only the longer case.
- **FIXED (round s43)** the Port Codes master: the e-invoice system's list
  (einvoice1.gst.gov.in/Others/MasterCodes, read 2026-12-07, 1,063 rows) is transcribed in
  `ledgerly-model` port.rs, checked against the page's table text by SHA-256, and the export head
  shows the port's name under a listed code (mock `sales-invoice.export`; tests
  `ledgerly-model/tests/s43_port.rs`, `s23_export_invoice_screen.rs::a_listed_port_code_shows_its_ports_name`,
  seen failing). An unlisted code is taken as typed, with no name under it: no product page read
  says a code outside the master is refused.
- **BUILT** (round s111) the export head searches the Port Codes list by code or name; Down or a
  click picks, and Enter keeps the typed code. No product page read shows a port list to pick from,
  so the list is Ledgerly's own.
- **NOT BUILT** (no source) the State field of a party outside India is shown as for any party: no
  product page read says how the product shows it, except the UAE's Emirates option (export
  e-invoice page), which is not built.
- **FIXED (round s67)** exports of services in the e-invoice: an export of services (voucher tax
  above) is EXPWP or EXPWOP like goods, the buyer URP with state and place of supply 96, the line
  IsServc Y; ExpDtls is written only from the shipping bill keys and the party's country, every
  field of it optional in the schema (EINVOICE_SCHEMA.xlsx, read 2026-11-27; its rules ask the
  ship-to port only for goods). `ledgerly-api/tests/s23_einvoice_exports.rs`.
- **FIXED (round s58)** the e-way bill JSON of a sale to an unregistered buyer or a consumer:
  `toGstin` is `URP`, the buyer's address and PIN as for a registered buyer, `toStateCode` and
  `actToStateCode` the buyer's State, which must be the invoice's place of supply (refused
  otherwise, and when the party has no State: a separate ship-to place is not written). The
  e-invoice of the same sale stays refused (B2C). Sources, read 2026-12-08 in the browser pane:
  the e-way bill system's Generate E-way Bill page
  (<https://docs.ewaybillgst.gov.in/apidocs/version1.03/generate-eway-bill.html>, Validations: "In
  case of unregistered person involved in the transaction, pass URP in these fields"; toStateCode
  "State of Supply"; CGST and SGST when fromStateCode and toStateCode are the same); the
  product's Generate e-Way Bill Online page (<https://help.tallysolutions.com/generate-e-way-bill-online/>:
  an unregistered party "will be reported as Unregistered Person (URP)"). A composition or UIN
  buyer stays refused (no text read covers them here). Tests (seen failing,
  `s58-seen-failing/api-ewb-unregistered.txt`): `ledgerly-api/tests/s58_eway_bill_unregistered.rs`.
- **DELIBERATE (round s58, was FIX)** an e-way bill of a stock transfer between godowns (a stock
  journal): the product records a branch transfer with e-way bill details as a Delivery Note with
  the branch as Party A/c, a sales ledger and tax ledgers, and for another State a sales invoice
  against the note (<https://help.tallysolutions.com/branch-transfer-with-ewb-details/>, read
  2026-12-08); no product page read gives a stock journal e-way bill details, so godowns get no
  address for one. The delivery-note line below covers the product's route.
- **FIXED (round s88, was FIX)** e-way bills of a delivery note (the branch transfer route above): the note's tax is not
  computed by voucher tax, and the e-way bill system validates the document type against the
  supply and sub-supply type ("Document type is validated against the supply and sub supply
  type", Generate page above), whose matrix (the master codes page) was not read in round s58; the
  sub type would be the user's answer, never a default.
  Round s59 (read 2026-12-08 in the browser pane): the matrix is public at
  <https://docs.ewaybillgst.gov.in/apidocs/sub-docType-mapping.html> ("Validating the Supply Type
  with Document Type"; outward Job Work, SKD/CKD/Lots, Recipient not known, For own Use, Exhibition
  or fairs, Line Sales and Others take a Delivery Challan; Recipient not known, For own Use,
  Exhibition or fairs and Line Sales go from Self to Self) and the codes at
  <https://docs.ewaybillgst.gov.in/apidocs/master-codes-list.html> (sub supply type 1 Supply to 12
  Exhibition or Fairs; document type CHL Delivery Challan, OTH Others; the round s58 URL under
  `version1.03/` was 404). The matrix does not settle the product's route: outward Supply takes
  only a Tax Invoice or a Bill of Supply, and a Delivery Challan goes only with Job Work,
  SKD/CKD/Lots, Recipient not known, For own Use, Exhibition or fairs, Line Sales or Others, so
  neither page says which sub type the product's branch-transfer note (a Delivery Note with a
  sales ledger and tax ledgers) takes, nor what taxable value and tax amounts a challan for a
  movement that is not a supply carries. Voucher tax also does not compute a delivery note's
  tax. Building it needs a text that settles both; never a default sub type.
  Round s88 (read 2026-12-20 in the browser pane): the matrix and codes pages above again, the
  Generate page (<https://docs.ewaybillgst.gov.in/apidocs/version1.03/generate-eway-bill.html>:
  `subSupplyDesc` at most 20 characters, Line Sales up to 300 km, CGST and SGST within a State and
  IGST between States), rule 55 of the CGST Rules
  (<https://taxinformation.cbic.gov.in/content/html/tax_repository/gst/rules/cgst_rules/active/chapter6/rule55_v1.00.html>:
  a challan states the taxable value, and the tax rate and amount only where the transportation
  is for supply to the consignee) and rule 138 Explanation 2
  (<https://taxinformation.cbic.gov.in/content/html/tax_repository/gst/rules/cgst_rules/active/chapter16/rule138_v1.00.html>:
  the consignment value includes the tax charged in the document, and leaves out exempt supply in
  a document that mixes it with taxable supply). Built: the user picks the sub supply type
  (Others, For own use, Job work, SKD/CKD/Lots, Line sales, Recipient not known, Exhibition or
  fairs; never taken from the party's name), the document type is Delivery Challan, and the
  validator refuses a pairing the matrix does not give (outward Supply and Export take no
  challan; the Self to Self types need the company's own GSTIN as recipient; Job Work and
  SKD/CKD need another one or none). A branch with another GSTIN is Others, with a description
  of up to 20 characters. A note that posts tax on CGST, SGST or IGST lines has the tax worked
  out again by the engine as for an invoice and is refused, naming the note and both figures,
  when the posted tax differs or has no place of supply; a note with no tax lines writes the
  taxable value only, with zero rates, as rule 55 gives. A note with some taxed and some
  untaxed lines, cess, UTGST, TDS, TCS or a Composition, SEZ, UIN or overseas party is refused
  naming the note (no source read settles those). Same-PIN 100 km, 180-day and value-threshold
  checks are not made (as for an invoice). A delivery note changes neither GSTR-1 nor GSTR-3B.
  Screen: the voucher view of a delivery note shows an e-way bill card (Alt+B, Alt+W) with a
  "Goods move for" choice; the CLI is `edoc ewb --delivery-note --sub-supply ... --description`.
  Mock states `balance-sheet.voucher-note-ewb` and `balance-sheet.voucher-note-ewb-partb`
  (screenshots not captured: nothing was run). Tests:
  `ledgerly-api/tests/s88_note_eway_bill.rs`, `ledgerly-gst-formats/tests/s88_ewb_challan.rs`,
  `ledgerly-app/tests/s88_note_card.rs` (not run locally; GitHub CI compiles them). The product's
  own help page on the branch-transfer e-way bill was not re-read this round.
- **FIXED (round s94)** a delivery note records why its goods move, GSTR-1 Table 13 counts it in
  rows 9 to 12, and the e-way bill takes its sub supply type from it where a source maps the two.
  Sources read 2026-12-20: rule 55 of the CGST Rules
  (<https://taxinformation.cbic.gov.in/content/html/tax_repository/gst/rules/cgst_rules/active/chapter6/rule55_v1.00.html>:
  a challan is issued for supply of liquid gas where the quantity is not known, transportation for
  job work, transportation for reasons other than supply, and other supplies the Board notifies;
  it does not name supply on approval); the form GSTR-1 through a copy at img-www.gstzen.in
  (Table 13 rows 9 "Delivery Challan for job work", 10 "for supply on approval", 11 "in case of
  liquid gas", 12 "in cases other than by way of supply (excluding at S no. 9 to 11)"; columns
  Sr. No. from and to, total number, cancelled, net issued; the copy holds no instructions for
  Table 13); the GST Council flyer, chapter 33
  (<https://gstcouncil.gov.in/sites/default/files/e-version-gst-flyers/51_GST_Flyer_Chapter33.pdf>:
  Table 13 holds documents "issued and/or cancelled" in the period, delivery challans included);
  the e-way bill matrix (<https://docs.ewaybillgst.gov.in/apidocs/sub-docType-mapping.html>); the
  accounting product's delivery note page (<https://help.tallysolutions.com/delivery-note/>) and
  branch transfer page (<https://help.tallysolutions.com/branch-transfer-with-ewb-details/>):
  neither has a field for a purpose, so the place (the note's head) and the four choices follow the
  form. **Built:** `DeliveryPurpose` (job work, supply on approval, liquid gas, other), optional and
  stored with the voucher, so older files open with none; the note screen's "Goods move for"
  choice, `stock note --purpose`, kept by an alteration, a re-pull and an import over a saved note.
  Table 13 counts a note with a purpose in its row with first and last number, total, cancelled and
  net, as invoices are; a cancelled note counts as cancelled; a note later invoiced still counts
  (no source takes it out); a note with no purpose is named as before. **Settled by no source:**
  how a row gives its first and last number when its series is mixed with other purposes (or with
  notes with no purpose): such a row is not counted and its notes are named with the reason.
  **E-way bill:** only job work maps (rule 55(1)(b) and the matrix's Job Work with a Delivery
  Challan); supply on approval, liquid gas and other cases map to no sub type in any page read, so
  the user still picks; a pick the user made wins; `edoc ewb --delivery-note` takes Job work from
  the note when `--sub-supply` is left out. Mock state `stock-note.purpose` (no screenshot: nothing
  was run). Tests: `ledgerly-api/tests/s94_delivery_note_purpose.rs`,
  `ledgerly-model/tests/s94_delivery_purpose.rs`, `ledgerly-app/tests/s94_note_purpose.rs` (not
  run locally; GitHub CI compiles them). Section 31(7) and the product's own treatment of a
  delivery challan in its GSTR-1 document summary were not read.
- **NOT BUILT** (round s59) transport mode 6, Metro Rail, added to the e-way bill system on
  21/11/2026 (master codes page above; release notes,
  <https://docs.ewaybillgst.gov.in/apidocs/release-notes.html>, read 2026-12-08): the fields it
  requires are in the GSTN advisory, a PDF (`Documents/ewb_metrorail_advisory.pdf` on the same
  site) not opened without the user's yes, so the mode is not offered.
  Round s59, the advisory read (2026-12-08, with the user's yes; dated 20 November 2026): Metro
  Rail is a mode under Notification 05/2026-Central Tax (effective 1 November 2026, Rule 138(2A)),
  the Transport Document Number is mandatory with it, and it is live for web users but for API
  users only in the sandbox ("The availability of the facility in the API Production environment
  will be communicated separately"). The advisory does not say whether the JSON upload this app
  writes counts as web or API, so mode 6 stays not offered. Round s111: nothing new could be read.
- **FIXED (round s59)** 14-digit e-way bill numbers: GSTN's advisory "Revision in E-Way Bill and
  Consolidated E-Way Bill Numbering Formats w.e.f. 1 January 2027" of 4 November 2026
  (<https://docs.ewaybillgst.gov.in/Documents/ewb_no_14digits_advisory.pdf>, read 2026-12-08 with
  the user's yes) takes the number from 12 digits to 14 "with effect from 1 January 2027". A number
  typed in, or in the IRP's answer with an IRN (`EwbNo`), records when it has 12 digits (any date)
  or 14 digits for a bill generated on or after 1 January 2027 IST; anything else is refused with
  its reason and nothing is stored (the whole IRP answer, in that case). Consolidated e-way bills
  are not built. Tests (seen failing, `s59-seen-failing/api-ewb-14-digits-2027.txt`,
  `api-irp-ewb-14-digits.txt`): `s23_eway_bill.rs::a_14_digit_e_way_bill_number_records_from_1_january_2027`,
  `s23_irn.rs::the_irp_answers_e_way_bill_number_follows_the_1_january_2027_change`.
- **BUILT (round s110)** the distance is kept with the e-way bill, and an
  extension with a greater remaining distance is refused
  (<https://help.tallysolutions.com/ewb-extension-distance-error/>, read 2026-12-21; the portal's
  own page could not be reached). A bill whose distance was never given is not checked. **NOT
  VERIFIED** the bulk e-way bill JSON's `version` value against a public source.
- **DELIBERATE** `balance-sheet.voucher-irn-mismatch` is captured with SI/0412 re-dated to 15 Nov
  after its IRN (the mock keeps 14 Nov); a change to a QR code field is what makes the mismatch.
- **DELIBERATE** a credit note's voucher view has the same e-Invoice card (a credit note is a `CRN`
  e-invoice); the mock's sample has no credit note, so there is no capture of it.
- **DELIBERATE** the bulk result's rows are numbered as lines of the file, the header being line 1,
  so the first invoice is row 2 (`einvoice.bulk-imported`).
- **BUILT, PARTLY REFUSED** (round s110) e-invoice JSON for reverse-charge
  self-invoices (`RCMDOM`, schema version 1.2) from 1 January 2027 (Notifications 04/2026-CT and
  05/2026-CT, and tutorial.gst.gov.in, read 2026-12-21). **NOT BUILT** import of services
  (`RCMIMP`), the voluntary window from 15 December 2026 (its advisory was not opened), the QR code
  on the printed self-invoice, and goods booked on a ledger. **NOT VERIFIED** that the portal
  accepts version 1.2 files made here.
- **OPEN** (round s111) an e-invoice is refused when its items' taxes, each rounded, miss the
  voucher's tax by a paisa: the portal's validation pages could not be reached on 2026-12-25, so
  its tolerance is unread and no amount is changed to fit.

## Inventory depth (`sales-invoice.godown-allocation`, `godown-summary.*`, round s25)

Sources read 2026-11-29: the godowns FAQ
(<https://help.tallysolutions.com/tally-prime/godowns-locations/godowns-locations-faq-tally/>),
inventory storage using godowns
(<https://help.tallysolutions.com/tally/inventory-storage-using-godowns-locations-tally/>) and the
Godown Summary (<https://help.tallysolutions.com/godown-summary-tally/>).

- Item invoices in a company with more than one godown are no longer refused: Enter on the item
  (or on the quantity) opens Stock Item Allocations, one godown and quantity per row, End of List
  on an empty godown; the line's quantity is the sum. With one godown nothing is asked, as the FAQ
  says (Main Location).
- **DELIBERATE** the line keeps one rate and one discount, and each allocation's amount is its
  quantity at that rate. A different rate per godown is entered as a second line of the same item.
  The model stores one rate per item line; storing per-allocation rates would change every reader
  of the line's amount.
- **DELIBERATE** a typed line amount (no rate) is refused when the line is split across godowns:
  no source says how a typed amount divides, and dividing it by quantity could leave a paisa that
  belongs to no godown.
- The godown summary shows the closing balance (quantity, unit, rate, value), which is the
  product's default: the release 5.5 Godown Summary page
  (<https://help.tallysolutions.com/docs/te9rel55/Reports/Display_Inventory_Reports/Location_Godown_Summary.htm>,
  read 2026-11-30) has "Show goods inwards?", "Show goods outwards?" and "Show Opening Balance?"
  each "set to 'No'" by default. The engine's report has the opening, inwards and outwards
  columns too (`ledgerly export stock godown-summary` writes them).
- **DELIBERATE** an item held in more than one godown has no value in each godown (`Unsupported`,
  and so is that godown's value): stock is valued per item across godowns and no source gives the
  value of an item in one of several godowns. The totals are the item's own values, the same as the
  stock summary's.
- **DELIBERATE** a godown row's unit: the engine gives a godown's quantity only when its items share
  a unit, and the row shows the quantity without the unit's symbol (the mock does the same).
  Round s32 audit: quantities in different units cannot be added, and the mock draws the row the
  same way.
- Sub-godowns in the godown summary (round s27; the release 6.5 Godown Summary page,
  <https://help.tallysolutions.com/docs/te9rel65/Creating_Masters/Inventory_Info/godown-summary.htm>,
  read 2026-11-30: the report follows "the hierarchy created", and a parent godown "will
  summarise the stock" of the godowns under it). A sub-godown is listed under its parent one
  level down; a parent's row sums its whole hierarchy, and it is shown even with no stock of its
  own when a godown under it has some. Its own items come under it, then its sub-godowns. The
  screen and the CLI show the engine's rows as they are. **DIFFERENT** every level is open at
  once, as Shift+Enter "till the last level" shows it; Enter on a parent does not open its
  sub-godowns on a screen of their own.
- The stock, godown and batch summaries from the CLI (round s27): `ledgerly export stock
  stock-summary | godown-summary | batch-summary FILE --from --to --out FILE.csv|.xlsx`, the
  report engine's rows and columns as the export writes any report.

### Batches (`sales-invoice.batch-allocation`, `batch-summary.default`, `masters.create-item-batches`)

Sources read 2026-11-29: batches setup (<https://help.tallysolutions.com/batches-setup/>),
batches (<https://help.tallysolutions.com/batches/>) and sales from specific batches
(<https://help.tallysolutions.com/sales-with-batches/>: on a sale, "Select an active Batch or
create a New Number", so New Number is offered on sales and purchases alike).

- A stock item set to Track batches can also track the date of manufacturing and use expiry dates.
  An item line of such an item opens Stock Item Allocations with the batch (an existing batch, or
  a new number with New Number), the dates the item tracks and the quantity, plus the godown when
  the company has more than one. A new batch is created when the invoice is saved, just before
  the voucher is posted. The store refuses a batch that belongs to another item.
- **Batch summary** (report menu and palette, "Batch Summary"): every item kept in batches with
  its batches under it, with the stock summary's columns from the stock engine.
- **DELIBERATE** a batch of an item held in more than one batch has no rate or value of its own
  (`Unsupported` in the engine, blank on the screen with the note under the table): stock is
  valued per item across its batches, and no source gives the value of one batch of several. The
  inwards value of a batch is its own. The item's figures and the totals are the stock summary's.
- **DELIBERATE** the batch summary lists every item kept in batches on one page; the product picks
  one item first. The figures are the same, and nothing is computed differently.
- **DELIBERATE** an existing batch's dates are shown, not edited, on the invoice (the sales page
  says they default from the batch and can be changed); a batch is edited on its own master, so
  one batch never carries two sets of dates.
- **DELIBERATE** the new batches of an invoice are created before the voucher is posted, each as a
  separate change; if the post is then refused, the new batch stays (with no stock), and saving
  the invoice again uses it.
- **BUILT** (round s111) a sale or delivery note from a batch whose recorded expiry is before the
  voucher's date says so and is not blocked (our choice: no current page says what voucher entry
  does). **NOT BUILT** the "Expired Batches only" filter of the batch summary
  (<https://help.tallysolutions.com/batch-summary/>).
- **BUILT** (round s111) an expiry typed as days, weeks, months or years after the manufacturing
  date (<https://help.tallysolutions.com/batches-setup/>, read 2026-12-25); the date it comes to is
  shown and stored. A month without that day is refused, since no page gives the rule.
- The batch summary screen shows each batch's Inwards and Outwards quantities of the period
  before its closing Quantity (round s27, mock `batch-summary.default`; the Batch Summary page
  <https://help.tallysolutions.com/batch-summary/>, read 2026-11-29: each batch's inward and
  outward quantities and its closing quantity). Every figure is the engine's. The CLI's
  `ledgerly export stock batch-summary` (round s27) has every column, values included.

### Stock journal (round s25, engine and API)

Sources read 2026-11-29: the stock journal (<https://help.tallysolutions.com/stock-journal/>: a
Source (Consumption) and a Destination (Production) side; a transfer "affects only your
inventory"), the inventory and manufacturing FAQ
(<https://help.tallysolutions.com/tally-prime/inventory-in-manufacturing/inventory-and-manufacturing-faq/>: a transfer carries the same
item, quantity and rate on both sides) and the stock items FAQ
(<https://help.tallysolutions.com/stock-items-faq/>: stock added "with Quantity and Rate on the
Destination (Production) side").

- Every line of a stock journal is on the Source or the Destination side, and no other voucher's
  line carries a side. Source lines send stock out of their godown (and batch), Destination lines
  bring it in. A stock journal changes no account.
- A transfer (the same item, quantity and amount on both sides) moves the quantity between
  godowns or batches and leaves the item's value as it was, under every valuation method. The
  stock summary leaves the transfer out of the item's inwards and outwards; the godown summary
  shows the quantity in each godown, and a godown's inwards value is not shown when a transfer
  went into it.
- Consumption and production: a Destination line adds the item at its amount, as a purchase does
  for average cost and FIFO; a Source line takes the item out at its valuation rate.
- **DELIBERATE** refused at posting, each with the reason: a transfer that loses or gains quantity
  (the page records the difference as a stock discrepancy, and no page gives its value); a
  transfer at another amount on each side; production at no value; production of an item valued
  at last purchase cost (no page says whether production sets that cost). An item a stock journal
  produced cannot later be changed to last purchase cost; the refusal names the journal. In each
  case accepting the entry would leave the closing stock with no figure, which blanks the stock
  summary, the balance sheet and the profit and loss for every item.
- **FIXED (round s110; was DELIBERATE)** a save that takes an item, or one of
  its godowns or batches, below zero is asked about, refused or allowed as the company chose,
  back-dated entries included. **DIFFERENT** refusing is our own choice: the help describes only a
  warning. Not checked: an item's opening stock lowered later.
- An additional cost given as a value per ledger is built: it makes the journal a manufacturing
  journal (see "Bills of materials and the manufacturing journal" below). **NOT BUILT** the
  additional cost as a percentage, the "Allow zero-valued transactions" option, stock
  discrepancies and transfers at another rate: no page gives how each is valued.
- **BUILT** (round s111) a stock journal from a workbook (the Side column), from a file or a pull,
  and in the file export; it is written to read back equal, and it prints. **NOT BUILT** one with
  additional costs or cost shares in the import and export, and a batch item from a workbook.
- The stock journal screen (Alt+F7; bare F7 stays the journal): a Source (Consumption) and a
  Destination (Production) list, each line an item, its godown (asked when the company has more
  than one), quantity, rate and amount; each side's total comes from the model; Enter on an empty
  item ends a side; Ctrl+A posts and the engine's refusal is the reason shown.
- A line of an item kept in batches asks its batch after the godown (round s27, mock
  `stock-journal.batch`; the Stock Journal page
  <https://help.tallysolutions.com/docs/te9rel55/Voucher_Entry/Inventory_Vouchers/Stock_Journal_Voucher.htm>,
  read 2026-11-30: each side's item with its godown and batch). A Source line names a batch the
  books hold; a Destination line may name a New Number, with its Mfg and Expiry dates when the
  item tracks them, created when the journal is saved. A batch item's line with no batch is
  refused with the reason. Before round s27 the screen posted such a line with no batch.
- **DIFFERENT** one batch per line: a quantity from two batches is two lines, where the product
  opens an allocation box per item with a row per godown and batch. The figures are the same.
- **NOT BUILT** on the screen: the rate filled in from the item's valuation rate (the stock journal
  page <https://help.tallysolutions.com/stock-journal/>, checked 2026-12-01, says the Rate and
  Amount are prefilled "if you have specified them" without naming the rate, so a filled rate
  could be the wrong number). The Day Book's voucher view shows the side of each line since round
  s110.

### Delivery and receipt notes, tracking numbers and rejections (round s25, engine, API and CLI)

Sources read 2026-11-29: the delivery note page (<https://help.tallysolutions.com/delivery-note/>),
the receipt note page (<https://help.tallysolutions.com/receipt-note/>) and the purchases FAQ
(<https://help.tallysolutions.com/purchases-faq/>).

- A delivery note sends stock out and a receipt note brings it in; neither changes an account.
  A Rejection In brings back goods a customer returned, a Rejection Out sends goods back to a
  supplier; both change stock only.
- A line of a note, a rejection or an invoice can carry a tracking number. A sales or purchase
  invoice line with a tracking number moves no stock: the note moved it. A receipt note with no
  tracking number is an inventory document only, as the receipt note page says for Not
  Applicable.
- The bills pending list (`Api::tracking_pending`, `ledgerly stock pending --side sales|purchase
  --on DATE`): per tracking number, party and item, the quantity noted (notes less rejections),
  billed and pending. A bill before the goods shows a negative pending quantity until its note
  arrives. Rows with nothing pending are left out.
- Refused at posting, each with the reason: a tracking number on another kind of voucher (a stock
  journal, say), an empty number, a number only the other side has (a note may open its own, round
  s110), another party's number, a line in another unit than its item's, and more returned than the
  notes moved by that date, or than the invoice a credit or debit note names (round s110). Not
  checked: a rejection with no tracking number, and a note whose reference matches no invoice.
- A purchase against a receipt note's tracking number at another rate revalues the stock of an
  **average cost** item, and a rejection out against the note comes off its inward cost, as the
  average cost page works them (te9rel60 "Average Cost",
  <https://help.tallysolutions.com/docs/te9rel60/Reports/Display_Inventory_Reports/costing_method_avg_cost.htm>,
  read 2026-11-29; its example is a test: 100 at 120.00 noted, bills at 125.00 and 135.00, 15
  sold, 5 rejected out, closing 80 for 10,404.21). The difference `bill amount - bill quantity x
  note amount / note quantity` is added to the pool on the bill's date; the rejection's quantity
  and value leave the pool on its date (`ledgerly_stock::tracking_value`). The stock summary,
  godown and batch summaries give no inwards or outwards value for such an item in the period: no
  page says how they show it.
- Pages read for it, 2026-11-29: the TallyPrime receipt note, delivery note and Purchase Bills
  Pending pages and the purchases FAQ (no valuation effect given); the average cost page (te9rel60
  and te9rel66, the same example); the FIFO page
  (<https://help.tallysolutions.com/article/Tally.ERP9/Reports/Display_Inventory_Reports/costing_method_fifo.htm>:
  the note's rate, nothing on a later bill); the Rejections In page
  (<https://help.tallysolutions.com/article/te9rel60/Voucher_Entry/Inventory_Vouchers/Rejections_In_Voucher_Sales_Returns.htm>:
  goods returned by a customer, no valuation effect).
- **DELIBERATE** refused, because no page gives a figure: a bill at another rate than its note
  for an item at FIFO, last purchase cost or standard cost (at posting, and in valuation if the
  method is changed later); a receipt note after a bill at another rate, or a bill dated before
  the note it differs from; receipt notes of one number and item at more than one rate; a
  difference finer than a paisa; any rejection out of an item not at average cost, and a
  rejection out with no tracking number at average cost (the stock is not valued: the page's
  rejection is against the note's number).
- The sales side needs nothing: average cost and FIFO ignore an issue's own value, so a sales
  invoice at another rate than its delivery note changes no stock value. A Rejection In comes back
  at cost, as a credit note's goods do (round s110); no page gives its effect on average cost.
- **FIXED (round s111)** a debit note line against a receipt note's tracking number moves no stock
  and comes off the billed quantity (the average cost page's 11 April entry). **DELIBERATE**
  refused at another rate than the receipt note, or above what was billed or rejected out: the
  example does not cover them. A change to the rejection out, the bill or the receipt note that
  would leave the debit note without them is refused, naming it. **NOT VERIFIED** the rule rests on
  an older release's page only (te9rel60 costing_method_avg_cost.htm, read 2026-12-25); no current
  page read says what a debit note under a tracking number does to stock or to the bills pending.
- **NOT VERIFIED** (round s110) last purchase cost takes every receipt as a purchase except goods
  a customer returned and goods received free, and uses the opening rate until the first purchase;
  no page says which receipts set that cost.
- **NOT VERIFIED** (round s110) average cost is worked year by year; stock below zero is worth the
  rate times the quantity, marked provisional (FIFO shows it at nothing); and a later year's trial
  balance shows opening stock on a line of its own. No page read gives these figures.
  **DELIBERATE** opening stock held both on a Stock-in-Hand ledger and on an item is refused in the
  profit and loss and the balance sheet, as it would count twice.
- A note not yet billed moves the closing stock on the profit and loss and the balance sheet and
  posts no entry: the TallyPrime delivery note, receipt note and Purchase Bills Pending pages give
  no accounting entry for it (it shows in the bills pending list).

### Delivery and receipt notes in the app (round s25, `stock-note.*`, `bills-pending.*`, `sales-invoice.tracking`)

- Alt+F8 Delivery Note, Alt+F9 Receipt Note, Ctrl+F6 Rejection In, Ctrl+F5 Rejection Out (the
  shortcut page read 2026-11-23, docs/research/02-ux-keyboard.md section 3.2): the party, then
  each line's item, Tracking No., godown (with more than one), quantity, rate and amount; the
  total is the engine's. A note's Tracking No. starts as its own number (the New Number of the
  pages); a rejection's list is the party's numbers still pending in the engine's bills pending
  list, with Not Applicable. Refusals (another party's number, say) are the engine's reason.
- Sales bills pending and Purchase bills pending (palette): the engine's list as on today, per
  tracking number, party and item, with the quantity noted, billed and pending.
- A sales or purchase invoice for a party with numbers pending shows a Tracking No. box under the
  head; the number picked goes on every stock line of the invoice, which then moves no stock.
- **DIFFERENT** the invoice's Tracking No. is one per invoice, picked from a list box with the
  mouse, not asked per line with the keyboard as the pages show; a bill of two notes is two
  invoices here. It keeps the shared invoice screen's key order unchanged.
- A note or rejection line of an item kept in batches asks its batch (round s27, mocks
  `stock-note.batch` and `stock-note.batch-new`; sales with batches
  <https://help.tallysolutions.com/sales-with-batches/> and purchase with batches
  <https://help.tallysolutions.com/purchase-with-batches/>, read 2026-11-30: "Select an active
  Batch or create a New Number"). Goods going out (a delivery note, a rejection out) name a batch
  the books hold; goods coming in (a receipt note, a rejection in) may name a New Number, with
  its Mfg and Expiry dates when the item tracks them, created when the note is saved, as on the
  invoice. An existing batch's dates are its master's, shown and not typed.
- **DIFFERENT** one batch per note line: a quantity from two batches is two lines, where the
  product opens an allocation box with a row per godown and batch. The figures are the same.
- **FIXED (round s111)** each invoice line has a tick for the tracking number; a cleared line moves
  its own stock. **DIFFERENT** one number per invoice, and the rest of a quantity is a second line.
- **DELIBERATE** an invoice line with no tracking number moves stock as before. An older release's
  receipt note page (<https://help.tallysolutions.com/docs/te9rel66/Voucher_Entry/Inventory_Vouchers/Receipt_Note_Voucher_GRN.htm>)
  says a purchase with Tracking No. Not Applicable updates the accounts "without increasing the
  stock"; that holds under a "use tracking numbers" company feature we do not have, and applied
  to every invoice it would drop the stock of every purchase. The TallyPrime page does not say it.
- Posting a note from the command line (round s27): `ledgerly stock note FILE --kind
  delivery-note | receipt-note | rejection-in | rejection-out --party --date --line
  item=NAME,qty=Q,rate=R[,godown=][,batch=][,tracking=][,order=]`, one `--line` per line. A
  note's line takes the note's own number as its Tracking No. unless one is given (the delivery
  note page's default); a rejection's line carries none unless given. The engine's refusal is
  the message, and nothing is posted then. A value with a comma goes in double quotes (round
  s110). It prints the voucher id and the number allocated.

### Physical stock (round s25, engine, API and CLI)

- Sources, read 2026-11-29: the physical stock page (<https://help.tallysolutions.com/physical-stock/>),
  the Physical Stock Register page
  (<https://help.tallysolutions.com/docs/te9rel65/Reports/Display_Inventory_Reports/Physical_Stock_Register.htm>):
  "the difference in stock is automatically added as inwards or outwards as the case may be",
  the physical stock voucher page
  (<https://help.tallysolutions.com/docs/te9rel62/Voucher_Entry/Inventory_Vouchers/PSV.htm>): later
  transactions use the counted balance, and the closing balance mismatch page
  (<https://help.tallysolutions.com/docs/te9rel64/Creating_Masters/Inventory_Info/rectify_closing_bal_mismatch.htm>):
  a count cannot be negative.
- A count below the book quantity (per item, godown and batch, on the count's date) is an outward
  of the shortage, valued by the item's costing method like any issue; a later count starts from
  the earlier one. An equal count changes nothing.
- Refused at posting, naming the count: a negative count, and any change (a backdated sale, a
  deleted purchase, an item alteration) that would leave a posted count above the book quantity.
- `Api::stock_positions` and `ledgerly stock held --on`: the quantity held per item, godown and
  batch on a date, the book side of a count.
- **FIXED in part (round s111)** a count above the book is an inward with no value of its own at
  last purchase cost (which needs a purchase or opening stock) and standard cost; the stock summary
  gives no inwards value for it. **NOT BUILT** at average cost and FIFO: no page gives its value;
  the refusal says to enter a stock journal first, then the count.
- **FIXED in part (round s111)** movements entered before a count on its date are in the book it is
  compared with (<https://help.tallysolutions.com/docs/te9rel65/>, PSV.htm, read 2026-12-25). **NOT
  BUILT** a movement entered after the count that day (the page's two sentences disagree), or a
  second count that day. An optional voucher is not a movement (round s110). **NOT VERIFIED** that
  the date closes at the count rests on older release pages only (te9rel65 PSV.htm and
  Physical_Stock_Register.htm, read 2026-12-25); no current page read says how a count and other
  entries of one date are ordered. That entry order (the voucher's id) decides what comes before
  the count is this program's own choice.
- The screen (Ctrl+F7, round s25, mock `physical-stock.*`): the date, then per line the item,
  its godown (asked when the company has more than one) and the quantity counted. Book is the
  engine's quantity held at the end of the day before the count (`Api::stock_positions`), and
  shows "..." while the engine answers; the screen works out no difference. The engine's refusal
  of an excess is the notice shown.
- **DIFFERENT** the screen asks no rate or amount on a count line: the store values a shortage at
  the item's costing method and ignores a count's own value, so a typed value would be a number
  shown and not used.
- A count of an item kept in batches asks the batch after the godown, one line per batch, each
  with the engine's book for that batch (round s27, mock `physical-stock.batch`; the physical
  stock page: "its godown and batch"). A count names a batch the books hold. The store now
  takes two counts of one item and godown in different batches on one date (it refused them as
  two counts of one item and godown before round s27).

### Sales and purchase orders (round s25, engine, API and CLI)

- Sources, read 2026-11-29: the sales order page (<https://help.tallysolutions.com/sales-order-tally/>):
  the party, an Order No. (per voucher, or per stock item), each item with its Due on date,
  quantity and rate; an order stays partly open until the rest is billed or closed. The delivery
  note page (<https://help.tallysolutions.com/delivery-note/>): a note against a sales order,
  selected under Order No(s), with the line's Order No. prefilled or Not Applicable. The Sales
  Order Outstandings page (<https://help.tallysolutions.com/sales-order-outstandings/>).
- An order moves no stock and no account. Every order line carries an Order No.; one number is
  one order voucher's; an order needs a party.
- A delivery note or sales invoice line may be against a sales order of the same party with that
  item; a receipt note or purchase invoice line, against a purchase order. Deleting, cancelling
  or altering an order that a note or invoice is against is refused, naming it.
- `Api::order_outstanding` and `ledgerly stock orders --side --on`: per Order No., party and
  item, ordered, done (moved by the notes and invoices against it) and pending, with the Due on
  date; a fully met line leaves the list.
- **FIXED (round s111)** an invoice line with both a tracking number and an Order No.: the order
  counts the note alone (<https://help.tallysolutions.com/receipt-notes/>, read 2026-12-25: both
  numbers are filled from the note). Refused when no note under the number is against the order, or
  more is billed than it moved. **NOT BUILT** the Order No. filled from the note.
- **NOT BUILT** a rejection against an order: the pages, read again 2026-12-25, show a rejection
  only against a tracking number, and none says whether the order reopens.
- Pre-closing an order (round s27). The pre-close page
  (<https://help.tallysolutions.com/pre-close-sales-order/>, read 2026-12-01): a Pre-Close
  Quantity with a Reason for Pre-Close, on the order (Alt+W, the Reason and the Closed on date),
  on a delivery note's line, or from the Sales Orders (Due Only) report (Space selects several
  orders, Alt+W opens them, Alt+W again sets each quantity, "Verify or modify"); "The Nett
  Balance column will display the balance quantity". The purchase orders page
  (<https://help.tallysolutions.com/purchase-orders/>, read 2026-12-01) closes a purchase order
  the same way. The engine keeps the quantity, the reason and the date on the line (`Preclose`):
  pending is ordered less moved less pre-closed, a line with nothing pending leaves the list, and
  the outstandings show Pre-closed, Nett Balance and the reasons. A pre-close needs a quantity
  above zero and a reason; on an order it needs a Closed on date on or after the order's date and
  counts from then, on a delivery note line against an order it counts from the note's date.
- `Api::preclose_orders` and `ledgerly stock preclose --side --order --party --item --qty
  --reason --on`: rows from the outstandings, kept on their order voucher (one alteration per
  order). `Api::preclose_order_completely`: every line's pending on the Closed on date, from the
  engine. `ledgerly stock orders` prints the pre-closed quantity and reasons.
- The screens (mock `order-outstanding.preclose`, `.preclosed`, `stock-note.preclose`,
  `balance-sheet.voucher-preclose`, `.voucher-preclosed`): the outstandings' Space and Alt+W
  panel (Alt+W sets the quantities, Ctrl+A saves, closed on the report's date); a delivery
  note's Pre-Close Qty and Reason for Pre-Close cells on a line against an order; Alt+W on a
  saved sales or purchase order opened from a report, with the Reason and Closed on. The
  voucher view shows each pre-closed line under the items.
- **DELIBERATE** a pre-close above what is pending is refused, over both sides and every date.
  Wrong-number risk if allowed: pending would go below zero and the outstandings would show a
  negative balance that no goods moved.
- **DELIBERATE** a pre-close on an order line needs its Closed on date. Wrong-number risk if
  absent: the pre-closed quantity would count from the order's date and an outstandings report
  dated between the order and the close would show too little pending.
- **DELIBERATE** a receipt note, a sales or purchase invoice, a rejection or any other voucher
  takes no pre-close (the receipt notes page <https://help.tallysolutions.com/receipt-notes/> and
  the purchase pages <https://help.tallysolutions.com/track-purchases/>,
  <https://help.tallysolutions.com/purchase-process-in-tallyprime/>, read 2026-12-01, show
  none; <https://help.tallysolutions.com/pre-close-purchase-order/> is not found). Wrong-number
  risk if guessed: a pre-close on a voucher the pages do not describe could close pending
  quantity in a way Tally does not.
- **DELIBERATE** a second pre-close on an order line from the outstandings or Alt+W is refused
  ("alter the order to change it"). Wrong-number risk if merged: two reasons and two dates on one
  quantity would leave the date it counts from undefined.
- **DELIBERATE** a pre-close from the outstandings is closed on the report's date; the page
  names no date there. Wrong-number risk if another date were taken: the row would leave a
  report of that date with its quantity still counted, or the reverse.
- **DELIBERATE** the delivery note shows the pre-close cells on every line against an order,
  without an F12 option. No wrong-number risk: the cells only take what is typed.
- **FIXED (round s34)** re-opening a pre-closed order from a screen: it is done by removing the
  Pre-Close Quantity in an alteration. The delivery note alters on its own screen since round s33
  (mock `stock-note.alter`) with each line's Pre-Close Quantity and Reason as saved; cleared and
  saved, the order's rest is pending again in the order outstandings
  (`ledgerly-app/tests/s27_preclose_screens.rs`, 10 ordered, 4 + 4 delivered: 2 pending).
- **FIXED (round s111)** the value of a pending order is its balance at the order's rate less
  discount, when that is exact to the paisa, and the order's own amount while all of it is pending;
  otherwise no value, with the reason. Shown for the selected row. **NOT BUILT** a total, a stock
  group view, and the value in the CLI.
- The screens (round s25): Ctrl+F8 Sales Order and Ctrl+F9 Purchase Order (mock `order.*`), each
  line an item, its Order No. (starting at the number the engine predicts for the order), Due on,
  quantity and rate, with the engine's total and no godown. A delivery or receipt note shows an
  Order No. column when the party has an order pending in the engine's outstandings, offering
  the party's Order Nos. pending for the line's item, or Not Applicable (mock
  `stock-note.against-order`). A sales or purchase invoice for such a party has an Order No. box
  under the head (mock `sales-invoice.against-order`). Sales and Purchase order outstandings
  (palette, mock `order-outstanding.*`) list the engine's rows. The engine's refusals (a used
  Order No., another party's order, a line with a tracking number and an order) are the notice
  shown.
- **DIFFERENT** the invoice takes one Order No. for the whole invoice, not one per line: the
  number picked goes on the lines of the items the engine lists as pending on that order, and
  the other lines carry none. The sales order page's per-item Order No. on the invoice is not
  offered. The box sits on one row with its pending hint beside it; the mock puts the hint under
  a wider box.
- **FIXED (round s44)** the Order No(s) list in a delivery or receipt note's head (mock
  `stock-note.order-nos`). The delivery note (<https://help.tallysolutions.com/delivery-note/>)
  and receipt note (<https://help.tallysolutions.com/receipt-note/>) pages, read again 2026-12-07:
  the order is selected under Order No(s) in the party details, and the lines' stock item details
  and Order No. are then prefilled. Enter on a party with an order the engine lists as pending
  opens the list: End of List, then the party's pending orders. Enter on an order picks it and
  adds a line for each item the engine lists as pending on it, with its Order No. and the
  tracking number a typed line takes; Enter on it again unpicks it and drops its lines with
  nothing typed; a new party does the same for every pick. An alteration shows the stored lines'
  orders and keeps them. The per-line pick stays. Tests `ledgerly-app/tests/s44_order_nos.rs`
  (seen failing: `s44-seen-failing/order-nos-stubbed.log`, `order-nos-mutated-forget-and-skip.log`).
- **DIFFERENT** how several orders are picked under Order No(s): neither page says, so each Enter
  on an order picks or unpicks it and End of List leaves the list (our choice).
- **FIXED in part (round s111)** the rate on a line filled from Order No(s) unless it is
  discounted, and the quantity while nothing of the order has moved or been pre-closed. **NOT
  BUILT** the quantity of a part-delivered order: no page says whether the ordered or the pending
  figure is filled.

### Price levels and price lists (round s25, engine, API and CLI)

- Sources, read 2026-11-29: the price list page (<https://help.tallysolutions.com/price-list/>):
  price levels are named in F11; a price list is set per stock group and price level from an
  Applicable From date, each item with rates and discounts by quantity slab with From and Less
  Than, both blank for any quantity; revised prices go under a later Applicable From date; a
  party ledger can have a default price level. The sales with price list page
  (<https://help.tallysolutions.com/sales-with-price-list/>): the invoice's price level comes from
  the party ledger and can be changed; the rate comes from the list by price level, stock item,
  voucher date and quantity.
- A stock item carries its lists (`StockItem.prices`); a party ledger its default level
  (`PartyDetails.price_level`). `Api::price_for` and `ledgerly stock price --item --level --on
  --qty` give the rate and discount: the level's list with the latest Applicable From on or
  before the date, and in it the slab with From <= quantity < Less Than (the pages give no more
  on the bounds, so the words are taken as written). `Api::price_levels` lists the levels named.
- Refused when the item is saved: a blank level name, a list with no slab, a level and date given
  twice, a rate or bound below zero, a From not less than its Less Than, a discount outside 0 to
  100 per cent, overlapping slabs.
- **DELIBERATE** a quantity in no slab, a date before the level's first list, or a level with no
  list for the item gives no listed price, not a guessed rate.
- **DIFFERENT** lists are stored per stock item, not per stock group. There is no F11 switch and
  no price level master: a level exists once a list names it.
- Standard selling prices (sources, read 2026-11-29: the set up standard selling price page,
  <https://help.tallysolutions.com/set-up-standard-selling-price/>, a Standard Selling Price with
  an "Applicable From" date and a "Rate per" unit, picked up "based on the voucher date"; the
  sales with standard price page, <https://help.tallysolutions.com/sales-with-standard-price/>,
  with a Price Level selected "the rate defined in the corresponding Price List is applied"). A
  stock item carries dated standard selling prices per base unit (`StockItem.standard_prices`);
  where no level is selected, or the level's list does not cover the line (a quantity in no slab,
  a date before its first list, no list for the item), `price_for` and `ledgerly stock price`
  (without `--level`) give the standard selling price of the date, with no discount. A price
  below zero or two for one date is refused.
- **BUILT** (round s111) price lists, standard selling prices, standard costs and a party's price
  level from the import and the pull. An import again adds what is missing, keeps what is here and
  names each difference (<https://help.tallysolutions.com/import-data-faq/>, read 2026-12-25:
  updating a price list "is not supported currently"). **NOT VERIFIED** the ledger's `PRICELEVEL`
  tag.
- The screens (app, round s25). Sources as above, and the set up price list page
  (<https://help.tallysolutions.com/set-up-price-list/>, read 2026-11-29).
  - The party ledger form's field is labelled "Pricing level applicable", the help page's words
    (the round's brief said "Price level applicable"). It offers the levels the lists name and
    Not Applicable; a level is never typed there, since levels match exactly. It shows once a
    list names a level, or when the party already has one.
  - The Price List screen is reached from the palette ("Price list") only; the help page reaches it
    through the product's own menus, which the app does not copy. Its Stock group list adds "All
    items" (ours), and a group takes its sub-groups' items as well. It prefills from each item's
    list of exactly that level and Applicable From date; a list of an earlier date is not copied in.
    Rates and slab quantities are per the item's base unit. No help page read documents a rate per
    an alternate unit, so none is built: the set up price list page (read 2026-11-29) has only
    "From", "Less than", "Rate" and "Disc. %"; the price list page (read 2026-11-29) speaks of a
    quantity range only; the sales with price list page (read 2026-11-29) names no unit; the
    set up standard selling price page and the ERP 9 manage buying and selling prices page
    (<https://help.tallysolutions.com/docs/te9rel66/sales/selling-buying-prices-tally.htm>, read
    2026-11-29) give standard rates as "Rate per unit" only. An invoice line is always in the
    item's own unit, so a listed rate never meets a quantity in another unit.
  - Saving is one engine command for the whole list (`Command::SetPriceList`): every item's list
    is checked and its events committed in one store transaction, so a refusal of any item (its
    slabs overlap, it is given twice, it no longer exists) saves no item of the list.
  - The Standard Cost and Standard Selling Price rows are on the stock item form when an item is
    altered, not when it is created (the set up standard selling price page, read 2026-11-29:
    both are in the Standard Rates of an altered item, each an Applicable From date and a "Rate
    per" unit). Standard Cost rows are saved in date order, as the engine wants them; two for one
    date or one below zero is refused by the engine. Standard cost valuation needs a Standard
    Cost row, so a new item cannot take it until it is altered.
  - The sales invoice's Price Level is taken from the party's ledger and can be changed; the
    engine fills the rate and discount of each line whose rate is blank or still the engine's,
    and a rate typed is kept. A purchase invoice has no Price Level.
  - The level is saved on the voucher (`Voucher.price_level`, absent in records written before
    it, which keep their bytes and record hashes): the voucher view shows "Price Level: Dealer"
    above the narration (mock `balance-sheet.voucher-price-level`), and an alteration through
    the API, a pull again, or an XML import that overwrites the voucher keeps it (neither reads a
    level from the other program). The sales with price list page (read 2026-11-29) says the
    level is chosen on the invoice; it does not say whether the printed invoice shows it, so the
    print does not. The app has no voucher alteration screen yet, and the CLI has no voucher
    display, so neither shows the level.

### Bills of materials and the manufacturing journal (round s25, engine, API, CLI and app)

Sources, read 2026-11-29: the manage inventory in manufacturing page
(<https://help.tallysolutions.com/manage-inventory-in-manufacturing-tally/>), the manufacturing
journal page (<https://help.tallysolutions.com/manufacturing-journal/>), the release 6.3, 4.9 and
6.5 manufacturing journal voucher pages
(<https://help.tallysolutions.com/article/te9rel63/Voucher_Entry/Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>,
<https://help.tallysolutions.com/docs/te9rel49/03_VOUCHER_ENTRY_IN_TALLY/02_Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>,
<https://help.tallysolutions.com/docs/te9rel65/Voucher_Entry/Inventory_Vouchers/Manufacturing_Journal_Voucher.htm>)
and the inventory and manufacturing FAQ (<https://help.tallysolutions.com/inventory-and-manufacturing-faq/>).

- A stock item has bills of materials, each a Name of BOM, a Unit of manufacture and lines (item,
  godown, quantity for the unit of manufacture, and Component, Co-Product, By-Product or Scrap
  with its Rate (%)). The engine refuses a blank or repeated name, a unit of manufacture not above
  zero, no component, a line of the item itself or of a missing item or godown, a quantity or
  Rate (%) not above zero, percentages reaching 100, and an item both consumed and made. An item
  or godown named in a BOM cannot be deleted.
- The BOM fill scales each line by the quantity made over the unit of manufacture (worked out:
  each line is "required to create the unit of manufacture"). No page says how a scaled quantity
  rounds, so one finer than the unit allows gives no fill (`Unsupported`).
- The manufacturing journal is a stock journal whose Destination lines carry a % of Cost
  Allocation, or which carries an additional cost; the one Destination line without an
  allocation is the primary item. The engine works out each component's amount (quantity times the
  typed rate), the Effective Cost (Cost of Components plus the additional cost; release 4.9: its
  example takes 20,00,000 and 20,000 to 20,20,000), each allocated line's amount (Effective Cost
  times its %) and rate (amount over quantity), and the primary item's allocation (the rest) and
  Effective Rate. A posted journal whose amounts do not follow this is refused.
- The additional cost is a value per ledger, added to the Effective Cost and posted to no ledger
  (release 6.5: it "will be added to the stock item cost"). **NOT BUILT**: the additional cost as a
  Percentage (the manufacturing journal page: "select the additional cost ledger, if any, and enter
  the Percentage") and the stock journal's additional cost percentage (the FAQ): no page read says
  what the percentage is of. Pages checked: the five above and the release 6.3 page, whose
  additional cost text was not reached.
- No page says how an allocated amount or a rate rounds. An amount that is not a whole number of
  paise, or a rate that does not give the amount back exactly (1,000.00 over 3 units), is not
  worked out (`Unsupported`); this will refuse ordinary entries whose allocation does not divide
  evenly by the quantity. A line made into several godowns, or a line in a unit other than its
  item's, is not worked out either.
  Pages checked for a documented rounding, read 2026-11-29, none of which gives one for a voucher
  line's rate or a manufacturing allocation: the units of measurement page
  (<https://help.tallysolutions.com/units-of-measurement/>: up to four decimal places for a unit,
  "TallyPrime automatically rounds the value" beyond that, without saying how or of which figure);
  the release 6.1 quantity rounding page
  (<https://help.tallysolutions.com/docs/te9rel61/Creating_Masters/Inventory_Info/quantity_decimals_automatically_rounding_off.htm>:
  quantity only); the TDL data types page
  (<https://help.tallysolutions.com/data-types-operators-and-expressions-in-tdl/>: a price's
  decimals follow the currency master, a quantity's the unit master; no relation of rate to
  amount); the stock valuation FAQ (<https://help.tallysolutions.com/tally-prime/inventory/stock-valuation-faq/>:
  an average cost rate taken to five decimals, written "Round off/ Truncates", rounded in one step
  of its example and truncated in the next); the manage stock item page (<https://help.tallysolutions.com/tally-prime/inventory/manage-stock-item-tally/>: on
  an opening balance, a changed value refreshes the rate, with no rounding given, as a search
  summary reported it); and the
  manufacturing journal pages above. None says that a line's amount is kept and its rate only
  shown rounded, so no rate is rounded here.
- A pull again or an XML import takes the voucher's lines from the other program, which carry no
  % of Cost Allocation or additional cost, so the voucher becomes a plain stock journal with the
  amounts the file gives.
- `ledgerly stock bom FILE --item --bom --qty` prints the fill; with `--rate ITEM=RATE` for each
  component (and `--additional LEDGER=AMOUNT`) it prints the Cost of Components, additional cost,
  Effective Cost and each item made with its rate and amount. Nothing is posted from the CLI.
- The app (mock `bom.*`, `stock-journal.manufacture*`): the Bill of materials screen (palette)
  picks a stock item, fills its first BOM (or the one named in Name of BOM) and saves the BOM on
  the item by name, replacing the one of that name; the engine's refusal is the notice. **Ours**:
  the product enters a BOM from the stock item master (the manage inventory in manufacturing page:
  Set Components (BOM) on the item); here it is a screen of its own, as the item form has no room
  for a lines table. The Type of Item box takes the first type whose name starts with what is
  typed (Component before Co-Product).
- Ctrl+H on the stock journal turns it to Use for Manufacturing Journal and back (the
  manufacturing journal page). **Ours**: either way the lines typed go and the date stays, so
  nothing typed for one becomes part of the other; no page says what the product keeps. The head is the
  Date, Name of Product, Name of BOM, Godown (a company with more than one) and Quantity; the
  BOM's components fill the Source side with a rate box each, additional costs are a ledger and an
  amount, and the Destination side is the engine's lines. A work-out is shown only while the
  inputs it was made from are the ones on the screen; saving works it out again and posts it in
  one step. A journal the engine does not work out shows "Not computed" and its reason, and Save
  is off. A change to the books (a BOM altered, a voucher saved) drops the work-out shown and asks
  the engine again. Ctrl+D removes an additional cost row; Esc on a typed journal asks before
  dropping it.

## TDS and TCS (`tds.*`, `ledgerly tds`, card s25)

Sources, all read 2026-11-29: the Income-tax Act 1961 as amended
(incometaxindia.gov.in/income-tax-act: s.194C, 194H, 194J, 206AA, 206C, 206CC, 288B), the
Income-tax Act 2025 as amended by the Finance Act 2026 (incometaxindia.gov.in/income-tax-act-2025:
s.393, 394, 397, 402), the Income-tax Rules 1962 r.30 and Rules 2026 r.218 (deposit dates), and the
accounting product's TDS pages (help.tallysolutions.com/tally-prime/india-tds/, the TDS
outstandings and Form 26Q pages), which say Form 140 and Form 143 replace Form 26Q and 27EQ from
tax year 2026-27. The rule packs (`crates/ledgerly-tds/src/pack.rs`) cite the provision on every
rate.

- Natures of payment, each rate and threshold read 2026-11-30 in the built-in browser on
  incometaxindia.gov.in and cited in the rule pack: contractor (194C / 393(1) Sl. 6(i)),
  commission (194H / Sl. 1(ii)), professional and technical fees and director's remuneration
  (194J / Sl. 6(iii)); since S27 benefits or perquisites (194R / Sl. 8(iv), 10% over Rs 20,000
  in the year), virtual digital assets (194S / Sl. 8(vi), 1%; Rs 50,000 or Rs 10,000 by payer
  under the 1961 Act), purchase of goods (194Q / Sl. 8(ii), 0.1% of the year's purchases from a
  seller above Rs 50 lakh, by a buyer; 5% without PAN) and interest other than interest on
  securities (1961 s.194A for 2024-25 and 2025-26; 2025 Sl. 5(ii) and 5(iii) for tax year
  2026-27; 10%). Interest limits: Rs 5,000 (2024-25) or Rs 10,000 (from 1-4-2025, Act 7 of
  2025) for a payer other than a bank; for a bank, co-operative bank or post office Rs 40,000,
  or Rs 50,000 for a senior citizen (2024-25), then Rs 50,000, or Rs 1,00,000 for a senior
  citizen (s.194A(3)(i)(a) as substituted; Sl. 5(ii) D(a)/D(b)). The rates in force are the
  Finance Act 2024 (No. 1) and (No. 2), 2025 and 2026 First Schedule Part II, items 1(a)(i) and
  2(a)(i) (incometaxindia.gov.in/finance-acts, read 2026-11-30). Whether the company is a bank
  is asked on the details form (`tds deductor --bank yes|no`); a deductee's age (a date of birth,
  not an individual, or not recorded) on its role (`tds ledger --age`). A senior citizen is a
  resident sixty or more at any time in the year (s.194A(3) Explanation): one whose sixtieth
  birthday is on or before 31 March. An individual or HUF paid by a bank with no age recorded is
  refused. One whose sixtieth birthday is the next 1 April is counted from 31 March since round
  s110 (CBDT Circular 28/2016 as given in ICAI's study material for 2026-27, chapter 1, read
  2026-12-21).
  Section codes 94A (Form 26Q) and 1020, 1021, 1022 (Form 140). Whether the company is a buyer is
  answered per financial year on the details form (`tds deductor --buyer-year Y --buyer
  yes|no`); an unanswered year is refused.
- **BUILT, PARTLY** (round s110; was DELIBERATE) rent from 1 April 2026 (2025
  Act s.393(1) Table Sl. 2(ii): 2% on machinery, 10% on land or building, limit Rs 50,000 by the
  month of the voucher's date). A quarter's rent in one bill may therefore be taxed when each month
  alone is within the limit. Rent of 2025-26
  (194-I, same rates and monthly limit, Form 26Q codes 4IA and 4IB) was built in round s111 from ICAI's account
  (<https://resource.cdn.icai.org/88894bos-aps2299-m3-ch13.pdf>, 13.3.14, read 2026-12-25). **NOT
  BUILT** rent before 1-4-2025, 194-IB / Sl. 2(i), and two kinds of rent that pass the limit only
  together. The reasoning below is why it waited. The 1961 proviso
  (as substituted by
  Act 7 of 2025 from 1-4-2025, footnote 40) excuses rent "credited or paid for a month or part of
  a month" that does not exceed Rs 50,000, and Sl. 2 has the same monthly limit. A voucher does
  not carry the month or months its rent is for: one bill of Rs 1,20,000 for a quarter is Rs
  40,000 a month (no tax), while two bills for one month can cross the limit together, so
  deducting from voucher amounts or dates risks a wrong figure either way. The rent before
  1-4-2025 is not sourced (the page shows only the substituted text), and a payer within the
  turnover limit falls under 194-IB / Sl. 2(i), which Form 140 lists no code for.
- **FIX** interest from 1-4-2027: the rate is the rates in force, and the Finance Act 2027 is not
  enacted (checked 2026-12-06).
- **FIXED (round s60)** TDS in financial year 2023-24 on payments to residents, for every nature
  of the pack (194C, 194H, 194J(1)(a), (b) and (ba), 194R, 194S, 194Q and 194A), with s.206AA,
  s.206AB and the deposit dates. Each section was read as it stood in 2023 (the site keeps one
  text per year: wm.incometaxindia.gov.in/w/section-194c-51, -194h-31, -194j-27, -194r-1,
  -194s-1, -194q-2, -206aa-13 and -206ab-2, each marked "Year 2023", read 2026-12-08 in the
  browser pane); s.194A as amended by the Finance Act 2023 and that Act's First Schedule Part II
  items 1(a)(i) and 2(a)(i), 10% (incometaxindia.gov.in, read 2026-12-06 in round s32), and its
  2023 text, section-194a-56, read 2026-12-08. Every
  figure is the same as the first 2024-25 version: 194H 5% with Rs 15,000, 194J Rs 30,000 a
  clause, 194A Rs 40,000 / Rs 50,000 / Rs 5,000; the 2023 and 2024 texts of s.206AB differ only in
  their footnotes. Income-tax Rules r.30(2) gives the deposit dates; its footnotes
  (wm.incometaxindia.gov.in/w/rule-30-7) show sub-rule (2) last amended in 2016. Each 2023-24
  version cites its own 2023 text and ends on 31-3-2024, so no 2024-25 version reaches back
  (`ledgerly-tds/tests/s60_fy_2023_24.rs`; `s27_natures.rs` now asserts that every nature in
  2023-24 takes a 2023 text; `ledgerly-api/tests/s60_tds_2023_24.rs` works a 2023-24 contract
  through the API with the party's 2023-24 s.206AB answer). A later Act can reach back into a year, so each 2023 text was also
  compared, line by line, with both 2024 texts (Finance Act 2024 and Finance (No. 2) Act 2024):
  the first is the same for every one of these sections, 194A included; the second differs only where its
  footnotes give 1-10-2024 (194C's "work", 194H's rate), in 194R's clarifying Explanation 2 and in
  wording that sets no figure. The only changes reaching back into 2023-24 are in s.206C(1G)
  (Act No. 8 of 2024, w.r.e.f. 1-7-2023 and 1-10-2023), which the pack does not cover.
- **FIXED (round s61)** TCS in financial year 2023-24, for every nature of the pack (s.206C(1)
  (i) to (vii), (1C) and (1H)), with s.206CC, s.206CCA and the deposit dates. Read 2026-12-08 in
  the browser pane on wm.incometaxindia.gov.in: s.206C "Year 2023" (section-206c-33): liquor 1%,
  tendu leaves 5%, timber under a forest lease, timber by other mode and (v) any other forest
  produce 2.5% each, scrap and minerals 1%; (1C) 2% each; (1H) 0.1% above Rs 50 lakh, first
  proviso 1% without PAN; (9) names only (1) and (1C), so a certificate on a 2023-24 receipt stays
  refused (the 1-10-2024 date in `collect.rs` holds). s.206CC (section-206cc-5) and s.206CCA
  (section-206cca-2): twice the rate or 5%, not above 20%. r.37CA(2) (rule-37ca): one week from
  the end of the month, no March exception; its footnotes show the last amendment in 2020. The
  amendments that reach back into 2023-24 (Act No. 8 of 2024, footnotes 82b and 82c of
  section-206c-34, w.r.e.f. 1-7-2023 and 1-10-2023) are all in s.206C(1G) (remittances under the
  Liberalised Remittance Scheme and overseas tour packages), which the pack does not cover in any
  year (see below). s.206C(1)(v), other forest produce, reads 2.5% in both 2024 texts too
  (section-206c-34 and -35), so the nature, refused before 1-4-2025 as "not sourced", now collects
  2.5% in 2023-24 and 2024-25 (`ledgerly-tds/tests/s61_tcs_fy_2023_24.rs`,
  `ledgerly-api/tests/s61_tcs_2023_24.rs`: a 2023-24 sale or receipt reads the buyer's and the
  company's 2023-24 answers, never 2024-25's).
- **NOT BUILT** other forest produce obtained other than under a forest lease, sold before
  1-4-2025: s.206C(1)(v) (2023 and 2024 texts) collects 2.5% on any other forest produce, but
  the pack's nature is "under a forest lease" (the only one (iii) covers from 1-4-2025), so such
  produce has no nature to choose and nothing is collected on it.
- **NOT BUILT** TCS under s.206C(1G) (an authorised dealer's remittances under the Liberalised
  Remittance Scheme, a seller of overseas tour programme packages), any year: no nature for it
  in the pack. Its 2023-24 text was amended back to 1-7-2023 by Act No. 8 of 2024 (the rates
  between 1-7-2023 and 30-9-2023 are those of 1-4-2023, proviso 82c), so building it needs the
  dated versions.
  Rechecked 2026-12-25: from 1-4-2026 a tour package takes 2% with no limit (ICAI's chapter 13; the
  amending text was not read), but Form 143 still has two codes, 1088 up to and 1089 above a
  "threshold limit", and does not say which a flat-rate sale takes. Remittances need the remitter's
  undertaking of sums sent through other dealers, which the books do not hold.
- **FIXED (round s61)** TDS on a sum to a non-resident in 2023-24 and its Form 27Q return. The
  Finance Act 2023 First Schedule Part II (wm.incometaxindia.gov.in/w/first-schedule-102, "Finance
  Acts, Year 2023", read 2026-12-08) gives every line built the 2024-25 rate (other income 30%;
  interest in foreign currency, royalty, fees for technical services, other dividends and a
  non-resident Indian's investment income 20%; the dividend under the proviso 10%; a foreign
  company's pre-1976 agreements 50%) except a foreign company's "any other income", item
  2(b)(xiv), 40% (35% from 2024-25); its surcharge bands up to Rs 2 crore and for firms and
  foreign companies are those built; s.2(5) and s.2(12) (incometaxindia.gov.in/finance-acts,
  Finance Acts as amended by Finance Act 2023, Section 2) apply Part II with surcharge and the 4%
  cess to a non-resident. A 2023-24 sum reads the party's 2023-24 s.206AB answer
  (`ledgerly-tds/tests/s61_non_resident_2023_24.rs`, `ledgerly-api/tests/
  s61_non_resident_2023_24.rs`). Form 27Q file format version 7.5 (tinpan.proteantech.in, read
  2026-12-08) takes statements for any financial year from 2007-08; the codes a row here takes
  (section 195, nature of remittance 16, 21, 27, 28, 49 and 99, remarks C and J, field 49) have no
  "applicable from" later than 2023-24, so the 2023-24 Form 27Q return lists its rows (its file
  stays refused for the rate field, as in every year). The party's surcharge answers are kept per
  party, not per year, as for the later years.
- **FIXED (round s61)** Forms 26Q and 27EQ for 2023-24: the returns and statement files of a
  2023-24 quarter are built (`ledgerly-api/tests/s61_statements_2023_24.rs`). Protean's file
  formats, sheet "File Format_R" (tinpan.proteantech.in/downloads/e-tds/, Form 26Q version 7.8 and
  Form 27EQ version 6.9, read 2026-12-08), take a statement for any financial year from 2007-08
  (batch header fields 16 and 17, 26Q rows 58-59, 27EQ rows 60-61). Every code a 2023-24 row
  takes is applicable to it: the 26Q section codes written (94A, 94C, 94H, 4JA, 4JB, 94Q, 94R,
  94S) apply from FY 2022-23 or earlier; 26Q remark U "from FY 2021-22 and Q2 onwards" (row 436),
  A (row 421) and C (row 423); 27EQ collection codes A to J and R (R "FY 2020-21 and Q3 onwards
  only", row 277; D until FY 2025-26 Q1, row 263), remark I "FY 2021-22 and Q2 onwards" (row
  421), remark A on code R "from FY 2024-25 Q3" (row 413, and a 2023-24 receipt takes no
  certificate), field 49 (opting out of s.115BAC(1A)) "Applicable from FY 2023-24 onwards" (row
  211). No rule depends on the 2023 versions of the formats. Receipts with no TCS write no row,
  as in 2024-25 (remark G, DELIBERATE below).
- **FIXED (round s61, begun in s60)** the role form asks whether a deductee (s.206AB) or a buyer
  (s.206CCA) was a specified person in 2023-24, apart from 2024-25 (mock `tds.role`,
  `tds.role-specified`, `tds.tcs-role`): each answer is kept for its own financial year and a
  2023-24 voucher reads only the 2023-24 one, so a 2023-24 entry is refused until that year is
  answered and never takes the 2024-25 answer (`ledgerly-app/tests/
  s60_tds_non_filer_2023_24_screen.rs`). s.206AB and s.206CCA as in 2023: section-206ab-2 and
  section-206cca-2 (wm.incometaxindia.gov.in, read 2026-12-08).
  `tds.role-specified` is captured since round s62: each list of the form is a radio group
  named by its caption for screen readers, and the capture driver clicks "Yes" inside the list
  "Specified person in 2023-24 (s.206AB)" (`ledgerly_app::ui::capture::find_named_in`; tests
  `s62_capture_in_list.rs` and `s62_role_form_click_in_list.rs`).
- **DELIBERATE** the interest exemptions of s.194A(3)(iii) to (v) and s.393(4) Table Sl. 7
  (interest to a bank, a financial corporation, LIC, UTI or an insurer, by a firm to its partner,
  by a co-operative society to its member) are not asked: such a ledger must not be given the
  interest role. Building an exemption list from the party's name or group would guess; the
  risk is a deduction on interest the Act exempts when the user gives such a ledger the role.
- **BUILT** TDS on a sum to a non-resident (1961 s.195; from 1-4-2026 the 2025 Act
  s.393(2) Table Sl. 17) for a deductee whose address names a country on the list other than
  India, whatever the expense ledger's nature: every nature in the pack
  deducts on a sum paid to a resident (s.194A(1), 194C(1), 194H, 194J(1), 194Q(1), 194R(1),
  194S(1), each opening "to a resident" or "to any resident"; incometaxindia.gov.in/income-tax-act,
  1961 Act as amended by Finance Act 2024 (No. 2), read 2026-12-01). Built: other income (Part II
  of the First Schedule, items 1(b)(i)(O) and 1(b)(ii)(N) "the whole of the other income" 30%,
  item 2(b)(xiv) "any other income" of a foreign company 35%), with Health and Education Cess 4%
  of tax and surcharge, for 2024-25, 2025-26 and 2026-27 (Finance (No. 2) Act 2024 s.2(5),
  s.2(12); Finance Act 2025 s.2(5), s.2(12); Finance Act 2026 s.3(7), s.3(16); all read
  2026-12-01 on incometaxindia.gov.in). The party's answers the books do not hold are asked
  (`ledgerly tds ledger --non-resident-income --treaty-claimed --within-surcharge-threshold`, or
  the app's role form), and the voucher is refused until they are answered. The voucher's TDS
  card shows the kind of income, the income-tax, surcharge and cess. A country name not on the
  list is refused outright: it cannot be told from a misspelt "India".
  - **FIX** treaty rates (s.90, s.90A; 2025 Act s.159): a claimed treaty rate is refused;
    no treaty table was read.
    Round s32 audit: the treaties are public (incometaxindia.gov.in); the source is public and was
    not read; reading it and building this waits for a round.
    Round s51 (law list item 3, part): 1961 s.90(2) and s.90A(2) read (wm.incometaxindia.gov.in
    /w/section-90 and /w/section-90a, 2026-12-07, browser pane): where an agreement applies to the
    assessee, "the provisions of this Act shall apply to the extent they are more beneficial to
    that assessee", so the deduction is at the lower of the Act's rate and the treaty's, which
    needs each treaty's article. The articles (Dividends, Interest, Royalties/FTS, Other income
    for the eight countries on the list) and the 2025 Act s.159 page (the site's /w/section-159
    pages did not show it under the 2025 Act) were not read in round s51.
    Round s55 (law list item 3, read 2026-12-08 in the browser pane, www.incometaxindia.gov.in/dtaa,
    UAE Comprehensive Agreement): its Article 22 (Other Income) makes items "not expressly dealt with
    in the foregoing articles" taxable only in the State of residence, unless effectively connected
    with a permanent establishment or fixed base in India (then Article 7 or 14). Whether a treaty
    lowers the deduction therefore turns on which article the sum falls under (immovable property,
    business profits, independent or dependent services, directors' fees, entertainers, other
    income), on a permanent establishment, on a tax residency certificate (s.90(4)) and on the
    treaty's limitation of benefits (Article 29; the synthesised MLI text is listed separately).
    Part II's "other income" is not the treaty's, and neither the books nor the party's answers say
    which article applies, so a claimed treaty rate stays refused. Since round s110 the refusal
    says how to enter such a tax by hand: on an expense ledger with no nature of payment. A
    deduction entered so has no row in the return and stops that quarter's statement file. **NOT
    BUILT** a rate stated by the user for a non-resident (treaty or lower rate).
  - **FIXED (round s58)** the Part II lines for interest, royalty, fees for technical services and
    dividends, from the rates read in round s54 (below) and the codes of the statement file
    formats the user approved (Form 27Q version 7.5, `form27Q-format-v7.5.xls`, sheet "File
    Format_R"; Form No. 144 (27Q) version 1.1, `form144-27Q-format-v1.2.xlsx`, sheet
    "FIleformat_R"; tinpan.proteantech.in, downloaded 2026-12-08 by the coordinator, kept outside
    the repository). Kinds of income: interest in foreign currency (by Government or an Indian
    concern) 20%; royalty (book, software or approved agreement) and fees for technical services
    20%; for a foreign company under an agreement of before 1 April 1976, 50% (refused for any
    other payee: its lines as read name no such agreement); dividend under the s.115A(1)(a)(A)
    proviso (2025 Act s.207(1) Table Sl. 2) 10%, refused without a PAN (the 20% floor and its
    non-resident exceptions); other dividend 20%. Codes: section 195 (27Q Annexure 2 row 264) and
    1057 (Form 144 Annexure 2 row 261) for every kind; nature of remittance 27Q Annexure 8 rows
    437-446 (dividend 16, fees for technical services 21, interest 27, royalty 49), Form 144
    Annexure 9 under 1057 rows 546-558 (interest 27, royalty 49 or 75 before 1976, fees 21 or 74
    before 1976, the proviso dividend 16). Form 144's code for other dividend: the annexure codes
    dividends by the serial of s.207(1)'s table (73 for Sl. No. 1, 16 for Sl. No. 2); round s59
    read s.207 (incometaxindia.gov.in, Income-tax Act 2025 as amended by the Finance Act 2026,
    section 207, 2026-12-08): Sl. No. 1 is "Dividend [other than dividends specified against
    serial number 2]" at 20% and Sl. No. 2 the dividend from a unit in an International Financial
    Services Centre at 10%, so other dividend is coded 73 (row 547), test
    `s58_non_resident_lines.rs::form_144_codes_other_dividend_as_the_first_serial_of_s207_table`. The file itself is still refused for every
    non-resident row (the rate field, DELIBERATE below). Role form (mock `tds.role`), voucher TDS
    card, `tds ledger --non-resident-income`. Tests (seen failing, `s58-seen-failing/`):
    `ledgerly-tds/tests/s58_non_resident_lines.rs`,
    `s27_tds_non_resident_screen.rs::the_kinds_of_income_worked_out_are_offered_and_a_royalty_answer_is_saved`.
  - **FIXED (round s59)** a non-resident Indian's investment income: Part II item 1(b)(i)(A), 20%
    in 2024-25, 2025-26 and 2026-27 (the Finance Acts read in round s54, below), for an
    individual payee only (refused for a firm, a company or any other payee: Part II has the line
    only for a non-resident Indian). Definitions read 2026-12-08 in the browser pane: the 2025
    Act s.212 (incometaxindia.gov.in, Income-tax Act 2025 as amended by the Finance Act 2026,
    section 212): "investment income" is any income derived from a foreign exchange asset (shares
    in an Indian company, debentures of or deposits with an Indian public company, Central
    Government securities, acquired in convertible foreign exchange); a "non-resident Indian" is
    an individual, not a resident, who is a citizen of India or a person of Indian origin. For
    2024-25 and 2025-26 the 1961 Act s.115C (wm.incometaxindia.gov.in/w/section-115c, read
    2026-12-08) defines them in the same words, investment income leaving out dividends referred
    to in s.115-O. The
    option's name says so, and choosing it is the user's answer. Without a PAN the rate is the
    higher of 20% and 20%. Codes: 27Q section 195, nature of remittance 28 (Annexure 8 row 440);
    Form 144 section 1057, nature 28 (Annexure 9 row 549). Mock `tds.role` (option and hint),
    role form, voucher TDS card, `tds ledger --non-resident-income investment-income`. Tests
    (seen failing, `s59-seen-failing/`): `ledgerly-tds/tests/s59_non_resident_investment_income.rs`,
    `s27_tds_non_resident_screen.rs::a_non_resident_indians_investment_income_is_offered_and_saved`.
  - **DELIBERATE (round s59, was FIX)** capital gains on a sum to a non-resident: Part II's rates
    (round s54, below) apply to the gain, and the books hold only the sum paid, not the cost or
    the holding period; 2024-25 also splits on the transfer date (before or from 23 July 2024),
    the s.112A line applies only past Rs 1,25,000 of gains in the year, and the Form 27Q / Form
    144 nature codes (27Q Annexure 8 rows 441-451: 31, 66-72; Form 144 Annexure 9 rows 541-545
    and 550-554: 66-70) turn on which section the gain falls under. A figure worked on the sum
    paid would be wrong, so it stays refused: enter it on an expense ledger with no nature of
    payment, as for a treaty rate above.
  - **FIX** winnings (lotteries, crossword puzzles, card games, horse races, online games) of a
    non-resident: these are deducted under 1961 s.194B, s.194BB and s.194BA (Form 27Q section
    codes 94B, 4BB and 9BA, Annexure 2 rows 285-289; 2025 Act s.393(3) Table Sl. 1 to 3, Form
    144 codes 1058, 1060 and 1062, Annexure 2 rows 262-266), not s.195, and none of them is built
    for any payee; Part II gives 30% (round s54). Neither Annexure 8 nor Annexure 9 gives them a
    nature of remittance code. Building them needs those sections' own texts (the threshold,
    winnings in kind, net winnings from online games), not read yet.
    Earlier wording: the remaining Part II lines (capital gains, winnings, investment income):
    only "other income" and the lines above are offered.
    Round s32 audit: the Act is public; the source is public and was not read; reading it and
    building this waits for a round.
    Round s54 (law list item 4, read 2026-12-08, pages as in the surcharge line below; notes in
    claude-tmp/s32-sources/s54-finance-act-2025-part-ii.md): all three Acts give, for a
    non-resident other than a company, foreign-currency interest by Government or an Indian
    concern 20%, royalty and fees for technical services (agreement approved, or book/software)
    20%, dividend under the s.115A(1)(a)(A) proviso (2026: s.207(1) Sl. 2) 10%, other dividend
    20%, a non-resident Indian's investment income 20%, winnings 30%, and for a foreign company the
    same except royalty and FTS under agreements of before 1 April 1976 at 50%. Capital gains in
    2024-25 split on the transfer date (before or from 23 July 2024: 111A 15/20%, 112 and 112A
    10/12.5%, other LTCG 20/12.5%), 2025-26 and 2026-27 at 20% and 12.5%. Not built: each line
    carries conditions (approval of the agreement, its date, the payer being Government or an
    Indian concern), capital gains are taxed on the gain and not the sum paid, winnings fall under
    s.194B/194BB/194BA and not s.195, and each new line needs its own Form 27Q / Form 144 section
    and nature-of-remittance code (only "195"/"1057" and "99" were read, and the annexures are not
    kept here). Reading the annexures is the next step for interest, royalty, FTS and dividend.
  - **FIXED (round s54)** surcharge above the first threshold (Rs 50 lakh; Rs 1 crore for a firm
    or a foreign company), where the text gives one rate for the band. Read 2026-12-08 in the
    browser pane: Part II "Surcharge on income-tax" of the Finance (No. 2) Act 2024
    (wm.incometaxindia.gov.in/w/first-schedule-101, site "Year 2024 (No. 2)"), the Finance Act
    2025 (/w/first-schedule-100, "Year 2025"; confirmed by its Part I, for the assessment year
    commencing 1 April 2025, company test on the previous year 2022-23) and the Finance Act 2026
    (/w/first-schedule-104, "Year 2026"; Part II for s.393 of the 2025 Act, surcharge as a
    table). The same in all three: on "the income or the aggregate of such incomes paid or likely
    to be paid and subject to the deduction", 10% over Rs 50 lakh up to Rs 1 crore and 15% over
    Rs 1 crore up to Rs 2 crore for an individual, HUF, AOP, BOI or artificial juridical person;
    12% over Rs 1 crore for a firm; 2% over Rs 1 crore up to Rs 10 crore and 5% past it for a
    foreign company; no marginal relief in Part II. The party answers the band (role form "Year's
    sums past the first threshold", `tds ledger --surcharge-band`), read only when the sums are
    not within the first threshold; an answer saved before has no band and stays refused. Still
    refused, with the reason: an individual past Rs 2 crore (25%, 37% or 15% turn on the dividend
    and capital gains part and on s.115BAC(1A) / 2026 s.202), any "Other" payee (a co-operative
    society, 7% / 12%, or an AOP of companies only, 10% / 15%, cannot be told apart), a band below
    a firm's or company's first threshold, and the books' year total past the band's top
    (`ledgerly-tds/tests/s54_surcharge_band.rs`, `ledgerly-api/tests/s54_surcharge_band_compat.rs`,
    `ledgerly-cli/tests/s54_surcharge_band_cli.rs`, `ledgerly-app/tests/s27_tds_non_resident_screen.rs`).
  - **FIXED (round s55)** other income to a non-resident without a PAN: 1961 s.206AA(1)
    (wm.incometaxindia.gov.in/w/section-206aa-16) and the 2025 Act s.397(2)(b)(i) (/w/section-397-6),
    both read 2026-12-08, deduct at the higher of the provision's rate, the rates in force and 20%;
    s.195 (2025 s.393(2) Sl. 17) deducts at the rates in force, 30% or 35% for other income before
    surcharge and cess, always above 20%; the non-resident exceptions (s.206AA(7), s.397(2)(c)) lift
    only the 20% floor, so the figure is the one with a PAN whichever applies. The working is marked
    (`without_pan`), the row reads PANNOTAVBL with the basis "no PAN", and the statement file asks
    the payee's address, e-mail, phone and tax number abroad for remark C, which are not recorded, so
    it is refused (the Form 27Q / Form 144 files are refused for their rate field in any case).
    Not read in round s55: whether such a row, whose rate is not raised by s.206AA, takes remark C
    ("higher rate", `reason_code`) in the file formats; settle it from Protean's formats before any
    file refusal is lifted. Stored workings of before round s55 read with no mark
    (`ledgerly-api/tests/s55_without_pan_compat.rs`). A new Part II line below 20% is refused without a PAN until its floor is
    worked (`ledgerly-tds/tests/s55_non_resident_no_pan.rs`, `ledgerly-api/tests/s55_non_resident_no_pan.rs`).
  - **FIX** a 2024-25 specified person under s.206AB on a sum to a non-resident: refused.
    Round s32 audit: the Act is public; the source is public and was not read; reading it and
    building this waits for a round.
    Round s51 (law list item 6, read 2026-12-07 in the browser pane): 1961 s.206AA as the site
    gives it (wm.incometaxindia.gov.in/w/section-206aa and /w/section-206aa-1) has sub-sections
    (1) to (6) only: without a PAN, the higher of the Act's rate, the rates in force, or twenty
    per cent; sub-section (7), the non-resident exception, is not on either page. Income-tax
    Rules 1962 r.37BC (/w/rule-37bc): for a non-resident (not a company) or a foreign company
    without a PAN, s.206AA does not apply to interest, royalty, fees for technical services,
    dividend and payments on transfer of a capital asset if the deductee furnishes its name,
    e-mail id and contact number, its address abroad, a tax residency certificate where its
    country issues one, and its tax identification number there (r.37BC(1), (2)); nor to one
    whom s.139A does not cover on account of r.114AAB (r.37BC(3)). To build: a "documents under
    rule 37BC furnished" answer on a non-resident deductee (and the four details kept), the
    exception applied only for those five kinds of payment; the s.206AA sub-section (7) text and
    the 2025 Act's equivalent (and its rule) are still to be read. s.206AB (2024-25) not read.
    Round s53 (law list item 6, read 2026-12-08 in the browser pane): s.206AA(7) is on the
    site's later versions (wm.incometaxindia.gov.in/w/section-206aa-4 for 2013 onwards, -16 for
    the Act as amended by the Finance Act 2025, -19 for 2026): "The provisions of this section
    shall not apply to a non-resident, not being a company, or to a foreign company, in respect
    of (i) payment of interest on long-term bonds as referred to in section 194LC; and (ii) any
    other payment subject to such conditions as may be prescribed" (the conditions being r.37BC,
    read in round s51). The 2025 Act's equivalent is s.397(2) (/w/section-397-6, Income-tax Act
    2025 as in 2026): without a valid PAN, TDS at the higher of the provision's rate, the rates in
    force, or 5% for Table Sl. No. 8(ii) or 8(v) of s.393(1) and 20% otherwise (clause (b)(i));
    clause (c) keeps the same two non-resident exceptions (interest on long-term bonds of
    s.393(2) Table Sl. Nos. 2 to 4, and any other payment on prescribed conditions); clause (e)
    caps the rent of s.393(1) Sl. No. 2(i) at the last month's rent. The rule the 2025 Act
    prescribes in place of r.37BC was not read, so from 1-4-2026 the exception cannot be built
    yet. s.206AB as in force in 2024-25 (/w/section-206ab-3 and -4: Finance Acts 2024 (No. 1)
    and (No. 2)) is the text already built (Round s32 line on specified persons): its proviso
    leaves out a non-resident with no permanent establishment in India, and it was omitted by
    the Finance Act 2025 w.e.f. 1-4-2025 (/w/section-206ab-5). Not built in this round: the
    "rates in force" for a non-resident come from the Finance Act's First Schedule Part II (law
    list items 4 and 5, not yet read), and s.206AA(1) compares them with 20%, so the
    figure is not settled by what has been read; the line stays FIX.
    Round s59 (read 2026-12-08 in the browser pane, wm.incometaxindia.gov.in/w/section-206ab-4,
    the site's 2024 text; -5 shows it omitted by the Finance Act 2025 w.e.f. 1-4-2025): s.206AB(1)
    deducts "at the higher of" twice the rate in the relevant provision, "twice the rate or rates
    in force", or 5%; (2) takes the higher of that and s.206AA; (3) a specified person has not
    furnished the return of the preceding year with TDS and TCS of Rs 50,000 or more, not including
    "a non-resident who does not have a permanent establishment in India". Not built: s.195 deducts
    at the rates in force, which Part II gives as income-tax increased by surcharge with cess on
    both, and the section does not say whether "twice" doubles the income-tax rate alone or the
    whole of it; either choice could be a wrong figure, so it stays refused.
  - **BUILT** Form 27Q (Form 144 under the 2025 Act): the quarter's s.195 rows go in their own
    return and statement file, never in Form 26Q or Form 140, chosen by the working stored on
    the voucher. A challan's row counts only that return's deductions. Layout from Protean's
    `File_Format_27Q_Regular_Q1_to_Q4_Version_7.5` and the Form 144 format version 1.1
    (tinpan.proteantech.in/downloads/e-tds/, read 2026-12-01): DD section 195 (Form 144 1057),
    the split of field 14 to 16, grossing up "N", rate "as per the Income-tax Act" (code A),
    nature of remittance 99 (others), the country code from the party's address (Annexure 9 of
    27Q, Annexure 10 of 144). Asked, never filled in from the rows: that the opting-out answers
    are given for every deductee and which opted out, and for Form 27Q each challan's own
    income-tax, surcharge and cess (CD fields 22 to 24) as the challan shows them; Form 144's
    challan carries only its total. `ledgerly tds return --non-resident`, `ledgerly tds
    statement --non-resident --deductees-confirmed --challan-split PAYMENT=TAX,SURCHARGE,CESS`;
    on the TDS screen N on the quarterly return tab shows these rows, and Ctrl+E there asks the
    questions. The three lists (the rows, the split, the challans) show for every TDS deductor,
    empty when the quarter has no such row.
    - **DELIBERATE** DD field 26 (Form 144 field 28), "Rate at which Tax Deducted": the Form
      27Q and Form 144 files are refused, so neither is written. Risk: a wrong number in a filed
      statement, 30.0000 against 31.2000 for the same row, on our guess of whether surcharge and
      cess are in the rate. Read 2026-12-01 and not settling it: Protean's 27Q format 7.5 and
      Form 144 format 1.1; the Gazette text of Form No. 144 (its notes 4 and 12 put surcharge and
      cess in the total-tax columns, and the rate column has no note) and Form 27Q of the 1962
      Rules (tinpan.proteantech.in); the Form 144 FAQs and the note on Form 144
      (incometaxindia.gov.in); Protean's e-TDS FAQs; Protean's sample files (27QRQ1, for
      statements up to 2009-10, shows 20.0000 with cess 40 on 2,000 tax, an illustration only).
      TRACES tutorials (tdscpc.gov.in) did not render. The rows, the split and the challans
      still show; the statement form still asks its questions.
    - **DELIBERATE** a party address whose country is not in the file's country list: the file is
      refused, never given another country's code. A party whose address now names India is
      refused too: correct the address, or the voucher if the party is resident.
      Round s32 audit: another country's code would put the deductee in the wrong country in the
      statement.
    - **FIX** remitting at a treaty rate (DD field 35 code B) or under a certificate, and
      any nature of remittance but 99: treaty claims are refused when the voucher is worked, so
      only code A is written.
      Round s32 audit: the file format names the codes; treaty rates are not read (see above): the
      source is public and was not read; reading it and building this waits for a round.
    - A non-resident collectee has no separate TCS form: it is a row of Form 27EQ or Form 143. See
      the statement file of a non-resident collectee below.
    - `tds.statement-27q` is captured since round s31 on the TDS sample's 27Q variant
      (`ledgerly_sample::tds::create_tds_abroad_27q`, books from 1 Apr 2025, a paid Form 27Q row
      in January 2026), with the TDS screen opened as on 15 Apr 2026 so its last quarter is
      January to March 2026; the capture's own date stays 21-11-2026.
  Residence (s.6) is not in the books, so a non-resident with an address in India, or none, is
  still worked at the resident rate: the books carry no sign of it.
- **DELIBERATE** benefits and virtual digital assets in kind with the tax paid before release
  (Form 26Q codes 4RP and 4SP, Form 140 codes 1034 and 1038) are not built. The help records a
  benefit in kind as an ordinary 194R deduction, the TDS recovered from the business associate
  by journals ("How to Record TDS on Benefits under Section 194R",
  help.tallysolutions.com/tds-under-section-194r/, last updated 18-11-2026, read 2026-11-30),
  which Ledgerly does under 94R / 1033. The file formats define the other route: such a row
  carries tax deducted 0.00 and rate 0.0000 with tax deposited above 0.00, against a challan of
  minor head 100, advance tax (26Q sheet version 7.8, the rules under DD field 33 and the
  challan's minor head; Form 140 file format version 1.1, those under DD field 15 and the
  challan's minor head). The help says
  nothing of who pays that challan or how it is recorded, and Ledgerly's challans are all minor
  head 200; reporting such a payment against a minor head 200 challan, or without one, would
  give a file the utility rejects or a deposit the deductor did not make.
- **DELIBERATE** a purchase-of-goods row in Form 26Q or 140 carries the bill as the amount paid
  ("Mention the Amount paid to deductee", 26Q sheet version 7.8) while the tax is on the excess
  over Rs 50 lakh: the row's tax is then not the rate times its amount, and the validation
  utility may question it. Reporting only the excess would understate the amount paid.
- **DELIBERATE** a virtual digital asset under the 2025 Act paid by an individual or HUF within
  the turnover limit is refused: Sl. 12(a) of s.393(4) gives Rs 50,000 for a payer within the
  limit and with no business income, joining the two by neither "and" nor "or".
- **BUILT, PARTLY REFUSED** (round s98) TDS on an advance payment.
  Both Acts deduct "at the time of credit ... or at the time of payment ..., whichever is earlier"
  (1961 s.194C(1), <https://wm.incometaxindia.gov.in/w/section-194c>; 2025 s.393(1),
  <https://wm.incometaxindia.gov.in/w/section-393-6>; read 2026-12-20). A payment with an Advance
  reference and answers on Alt+J deducts at payment for contractors, commission, professional fees,
  technical fees and director remuneration; a bill set against it is taxed only on the part the
  advance did not cover, so the sum is taxed once. Each deduction is rounded on its own base, so
  the total can differ by a paisa from one rounding of the whole.
- **BUILT (round s111)** whether what a party paid back of an advance still counts towards the year's
  limits is asked where the tax turns on it, and kept on the voucher: neither Act nor ICAI's chapter 13
  says. A later voucher of the party and year follows the earlier answer, and asks again where they
  differ.
- **BUILT, PARTLY REFUSED** (round s111) TDS on an advance: one with GST on services shown
  separately (CBDT Circular 23/2017 as ICAI quotes it,
  <https://resource.cdn.icai.org/94601bos-aps5939-ch13.pdf>, 13.60 and 13.66, read 2026-12-25; the
  Board's copy could not be opened), an advance paid back by a receipt, two taxed advances of one
  nature and year sharing a reference, and goods above Rs 50 lakh. Still refused: GST in an advance
  for goods or not shown separately, a bill whose GST is in another proportion or that follows a
  part refund of such an advance, a voucher other than a bill or receipt set against an advance, a
  shared reference whose advances differ or were not taxed, a bill when the link to an open advance
  is not known, a voucher whose tax depends on counting an earlier year's advance, and other
  natures.
- **BUILT, PARTLY REFUSED** (round s110) several natures in one voucher, each
  worked with its own limit and rate, and TDS on an item (purchase) invoice
  (<https://help.tallysolutions.com/tds-on-purchase-of-goods-under-section-194q/>, read
  2026-12-21). Still refused: an item invoice with a contract's material on a ledger with no
  nature of payment (2025 Act Note to Sl. 6(i) and s.402(47)(e); since round s111 the refusal says
  how to enter each case), a purchase
  return, several natures to a party outside India, a limit crossed only by two natures together,
  and a foreign currency.
- **DELIBERATE** (round s110) TDS on a returned bill is not reversed, as the Act has the amount
  deducted paid (2025 Act s.397(3)(a), read 2026-12-21). **NOT BUILT** its adjustment against the
  next purchase of goods from the same seller (CBDT Circular 13/2021; the Department's site
  refused it again on 2026-12-25, and ICAI's account does not say how the year's limit, the
  statement row or the challan follow the adjustment).
- **DELIBERATE** (round s110) tax under 194Q found late goes on the original bill and the next bill
  waits; one challan is for one financial year; and a bill whose tax a later bill caught up is
  cancelled only after that later bill.
- **Built (s111)** rows with no tax: Y (optional) in Forms 26Q and 140, A and B in 27EQ and 143. Y is
  not taken for section codes 94Q, 1008, 1009 and 1028. **DELIBERATE** Y is off by default: a later
  catch-up row repeats the amount. The transporter provision was read in ICAI's text. **NOT BUILT** a
  warning when fewer than 85% of a statement's rows have a valid PAN, which the utility rejects
  (T-FV-4276).
- **OBSERVED (s111)** the engine's own files of Forms 26Q and 27EQ (2023-24 to 2025-26), 138, 140 and
  143, and the writer's of 27Q and 144, were accepted offline by the File Validation Utility 9.5 and
  1.2 on 2026-12-26: rows with tax under a Government office's book entry, and rows with none under a
  nil challan (`crates/ledgerly-tds/tests/fvu/README.md`). **NOT VERIFIED** rows with tax under a bank
  challan: the utility stops for the department's challan (`.csi`) file (T-FV-1041), which only a
  portal sign-in gives.
- **NOT VERIFIED** (round s110) a party's PAN is taken from its GSTIN when none is typed: no source
  read says that counts as furnished under s.206AA.
- **DELIBERATE** (round s110) a deposit is rounded up to the whole rupee and the difference goes to
  a ledger the user names (s.516 does not settle it). Interest under s.398(3)(a)(ii) is shown by
  two counts of months and never entered by itself; it is not shown for tax deducted before 1 April
  2026 or deducted late.
- **Built (s111)** TDS on a payment made from a bank line (the user gives the amount before TDS) and,
  when asked for, the working of imported vouchers where the tax agrees; the others are named and
  unchanged. **NOT BUILT** tax on several bank lines at once and on AI drafts.
- **Built (S27)** TCS at receipt on the sale of goods (1961 s.206C(1H),
  incometaxindia.gov.in/income-tax-act, read 2026-11-30), for receipts from 1-4-2024 to 31-3-2025: a buyer's role says whether its
  receipts collect TCS on the sale of goods, or whether the buyer deducts TDS on the goods
  (second proviso: nothing collected); the TCS details answer, per financial year, whether the
  company is a seller (turnover above Rs 10 crore in the preceding year, Explanation (b)); an
  unanswered year is refused. A receipt voucher crediting such a buyer collects 0.1% of the part
  of the year's receipts from that buyer above Rs 50 lakh (1% without PAN: the first proviso with
  s.206CC(1)); the TCS duty ledger is credited and the cash or bank line takes the tax, as the
  help enters the TCS duty ledger among the receipt's particulars (Tally.ERP 9 "TCS Changes in
  Budget 2020" and help.tallysolutions.com/tally/tcs-on-advance-receipts/, read 2026-11-30). The
  limit counts amounts received, as the help's "amount received that is over the threshold
  limit". From 1-4-2025 nothing is collected (third proviso, Act 7 of 2025). Form 27EQ code R.
  From a specified person (s.206CCA, incometaxindia.gov.in/income-tax-act as amended by the
  Finance Act 2024 (No. 2), read 2026-12-01: the preceding year's return not filed within the
  time, with TDS and TCS of Rs 50,000 or more) the rate is the higher of twice the rate or 5%, at
  most 20%, and with no PAN the higher of that and the s.206CC rate; the row takes remark I (27EQ
  v6.9 Annexure 6, to FY 2024-25). The buyer's answer is recorded per financial year
  (`tds ledger --non-filer-year --non-filer`, CLI only: the app's role form does not ask it, so
  an app user meets the refusal); an unanswered year is refused, as is a lower-collection
  certificate for a specified person.
  The TCS details form asks the seller answer for the current financial year and the TCS role
  form asks a buyer's answer (`tds deductor --seller-year --seller`, `tds ledger
  --sale-of-goods`); the voucher's TCS card shows the receipt and its part above the limit
  (the sale's card with two receipt rows; no mock state of its own beside `sales-invoice.tcs`).
- **DELIBERATE** 206C(1H): exported goods and buyers outside the Explanation's "buyer"
  (governments, embassies, local authorities, importers) are not asked: such a party must not
  be given the role. A buyer with the role is refused a sale of 206C(1) goods before 1-4-2025
  (the sub-section excludes them and a receipt cannot tell what it pays for). Receipts with no
  TCS (within the limit, or the buyer deducted TDS) write no statement row: the remark G row
  needs the buyer's TDS challan, which Ledgerly does not record.
- Specified persons before 1-4-2025, TDS under s.206AB and TCS on sales under s.206CCA
  (incometaxindia.gov.in/income-tax-act as amended by the Finance Act 2024 (No. 2), read
  2026-12-01 in the built-in browser; both omitted by the Finance Act 2025 w.e.f. 1-4-2025). A
  deductee or buyer records, per financial year, whether it is a specified person (the preceding
  year's return not filed within the time, with TDS and TCS of Rs 50,000 or more); a working
  dated before 1-4-2025 is refused while that year is unanswered, never taken as "no". TDS is at
  the higher of twice the provision's rate or 5%, with no cap, and with no PAN the higher of that
  and the s.206AA rate (sub-section (2)); every TDS nature in the pack is one s.206AB covers (its
  exclusions are ss.192, 192A, 194B, 194BA, 194BB, 194-IA, 194-IB, 194LBC, 194M and 194N). TCS,
  on a sale (206C(1)) or a receipt (206C(1H)), is at the higher of twice the rate or 5%, at most
  20%, and with no PAN the higher of that and the s.206CC rate. A lower-deduction or collection
  certificate for a specified person is refused (both sections apply notwithstanding the other
  provisions; which governs is not worked out). The 26Q row takes remark U (v7.8 Annexure, not
  for statements from FY 2025-26 Q1) and the 27EQ row remark I (v6.9 Annexure 6, to FY
  2024-25); such a row on Form 140 or 143 is refused. The answer is given with `tds ledger
  --non-filer-year 2024 --non-filer yes|no` on a deductee or a buyer and listed by `tds
  ledgers`, and in the app on the deductee and buyer role forms ("Specified person in 2024-25",
  not answered, no or yes); the voucher card names s.206AB or s.206CCA beside the rate, and the
  return's deductee table marks the row "Non-filer (s.206AB)" or "(s.206CCA)", as it marks "No
  PAN" and "Lower certificate"; `tds working` prints "s.206AB non-filer" or "s.206CCA
  non-filer". Where twice the rate equals the no-PAN rate (a 10% nature without a PAN: 20% both
  ways) the tax is the same and the row takes the s.206AB remark U; the 26Q sheet does not say
  which remark a tie takes (remark C needs only a structurally invalid PAN, which such a row has).
  Commencement: the site's version as amended by the Finance Act 2024 (No. 2), which carries that
  Act's later-dated amendments on s.206C (1-10-2024, 1-1-2025), shows none on s.206AB or
  s.206CCA; their last amendments are by the Finance Act 2023 (the proviso to sub-section (3) of
  each, w.e.f. 1-4-2023, and the 20% cap of s.206CCA, w.e.f. 1-7-2023), so one text governs from
  1-4-2024, when the pack starts, to its omission on 1-4-2025 (read 2026-12-01).
- Remark C (no PAN, s.206CC) on a 2024-25 Form 27EQ row of code R or a 206C(1) code: the v6.7
  format (fvu4, Annexure 6) lists C for any collection at the s.206CC rate; v6.9 adds that it
  applies to codes MA to MJ from FY 2025-26 Q1, which extends it to the new codes.
- s.206C(9) certificates on receipts: sub-section (1H) was in s.206C(9) only from 1-10-2024 (Act
  15 of 2024) to 31-3-2025 (Act 7 of 2025; incometaxindia.gov.in/income-tax-act, s.206C
  footnotes 79 to 81, read 2026-12-01). A receipt dated before 1-10-2024 from a buyer whose
  certificate covers that date is refused, not taken at the certificate's rate; Form 27EQ v6.9
  allows remark A on code R from FY 2024-25 Q3, the same date.
- **DELIBERATE** 206C(1F) (motor vehicle, or notified goods, of a value above Rs 10 lakh, 1% at
  receipt; substituted w.e.f. 1-1-2025 by Act 15 of 2024) is not built: the Rs 10 lakh is the
  value of one vehicle, which neither a receipt nor a sale's ledger line records (a line can hold
  several vehicles, and TCS is not worked on item invoices). Collecting on a line above Rs 10
  lakh would collect on two vehicles each within the limit. The text before 1-1-2025 and the
  2025 Act's row were not read.
- **NOT BUILT** the amount limit of a lower-deduction certificate (its rate and dates are used).
  The product's help does not say how a limit is entered or applied; checked 2026-11-30:
  help.tallysolutions.com/tally-prime/india-tds/tds-faq-tally/, /create-tds-masters/,
  /tally-prime/india-tds/tds-masters-tally/ and /docs/te9rel66/Tax_India/tds/tds-at-lower-rate.htm.
  Rechecked 2026-12-25: the 2025 Act s.395(1)(c), in ICAI's copy, speaks of rate and validity only,
  and the rules could not be read (incometaxindia.gov.in, 403).
- TCS collected under the 1961 Act is due within one week from the last day of the month, March
  included (Income-tax Rules 1962 r.37CA(2), incometaxindia.gov.in/income-tax-rules, read
  2026-11-30).
- **FIXED (round s61)** the deposit due date of a Government office. The TDS and TCS details of
  a Government office ask how it deposits (mock `tds.details-government`; `ledgerly tds deductor
  --government-challan yes|no`): without an income-tax challan (by book entry) the tax is due the
  day it is deducted or collected; with a challan, seven days from the end of the month, March
  included. Income-tax Rules 1962 r.30(1) (wm.incometaxindia.gov.in/w/rule-30-7) and r.37CA(1)
  (wm.incometaxindia.gov.in/w/rule-37ca), Rules 2026 r.218(1)
  (incometaxindia.gov.in/income-tax-rule-2026), read 2026-12-08: clause (a) the same day where
  the tax is paid without an income-tax challan, clause (b) within seven days from the end of
  the month where it is paid with one, with no March exception. While not
  answered, the due date is not worked out (`ledgerly-tds/tests/s61_government_deposit.rs`,
  `ledgerly-api/tests/s61_government_deposit.rs`, `ledgerly-app/tests/
  s61_government_deposit_screen.rs`, `ledgerly-cli/tests/s61_government_deposit_cli.rs`). The
  answer is one per office, as the details record the office: an office that pays some sums each
  way answers for the way it uses.
- The statement file for the file validation utility (S27): `Api::statement_file`,
  `ledgerly tds statement` and Ctrl+E on the Quarterly return tab (mock `tds.statement`,
  `tds.statement-refused`, `tds.statement-written`) write the quarter's file: FH, BH, then each
  challan (CD) followed by its rows (DD), `^`-delimited, each record ending CR LF. Every field
  is taken from Protean's file-format spreadsheets (<https://tinpan.proteantech.in/downloads/e-tds/>,
  read 2026-11-30): Form 26Q regular version 7.8
  (`File_Format_26Q_Regular_Q1_to_Q4_Version_7.8_27052025_201011.xls`, checked against 7.4) and
  Form 27EQ version 6.9 (`File_Format_27EQ_Regular_Q1_to_Q4_Version_6.9_ 27052025_201011.xls`,
  checked against 6.7) for periods before tax year 2026-27; Form 140
  (`Form Number 140 - 26Q - Q1 to Q4_22072026.xlsx`, version 1.1) and Form 143
  (`Form Number 143-27EQ - Q1 to Q4_22072026.xlsx`) from tax year 2026-27. The section,
  collection, deductee, state and deductor-category codes are the sheets' annexures. The file is
  refused, with the reason, while the quarter needs correction (a deduction unpaid or its
  challan not entered), while a mandatory field is empty (the company's PAN, PIN code, the
  e-mail, phone and responsible person's details recorded in the TDS or TCS details), when a
  date is after the file's creation date (note 8 of the sheets), or a value is longer than its
  field. The questions the books do not answer (file sequence number, an earlier regular
  statement and its token, changed addresses for 26Q and 27EQ, and for TCS that every collectee
  is resident and which opted out of the new tax regime) are asked, none chosen until answered.
  The file is not validated here: it is to be checked with the file validation utility before
  filing. Form 16A is not built.
- **FIXED (round s62)** the statement file of a Government office, Forms 26Q, 27Q, 27EQ and
  144 (mock `tds.details-government`, `tds.challan-book-entry`): the TDS and TCS details record
  its Annexure 4 category (Central or State Government, statutory body, autonomous body or local
  authority of either), the State of a State one (field 54, Annexure 5, the same codes as
  Annexure 1), the Annexure 3 ministry code and, for 99, its name (57, 58), PAO and DDO codes
  (55, 56) and registration numbers (60, 61), and the AIN of its PAO, TO or CDDO (68). The file
  writes each only where the format's rule column allows it, and refuses what the category
  needs and lacks: PAO and DDO codes for the Central Government; the ministry for the Central
  Government and its statutory and autonomous bodies (and none for a State Government, "for
  other deductor type no value should be provided"); the State for a State category; the AIN
  for a Central or State Government office depositing by book entry. An office depositing by
  book entry (the s61 answer "without an income-tax challan") enters its transfer voucher on
  the challan form: the Form 24G receipt number goes in challan field 16 (Form 144: 15), the
  DDO serial number in 14 (Form 144: 17) and not the bank challan number (12), By Book entry
  "Y" (37; Form 144 mode "B", 13) and no minor head (40: "mandatory ... if the deposit of tax
  is through challan"; Form 144 23 "as marked on challan"). Form 144 has fillers where the
  others have the PAO and DDO fields, so they are not written there. Sources: Protean file
  formats Form 26Q v7.8, 27Q v7.5, 27EQ v6.9 and Form No. 144 v1.2 (tinpan.proteantech.in/
  downloads/e-tds/, read 2026-12-08). Tests: `ledgerly-tds/tests/s62_government_statement.rs`,
  `ledgerly-api/tests/s62_government_statement.rs`, `ledgerly-app/tests/
  s62_government_statement_screen.rs`, `ledgerly-cli/tests/s62_government_statement_cli.rs`.
- **FIXED (round s66)** the statement file of a Government office in Forms 140 and 143 (tax year
  2026-27 on), written as Form 144's: batch header field 32 the Annexure 4 category, 54 the
  Annexure 5 State of a State category, 57 and 58 the Annexure 3 ministry (mandatory for a
  Central Government office, statutory body or autonomous body; none for a State Government) and
  68 the AIN of a Central or State Government office depositing by book adjustment. Fields 55,
  56, 60 and 61 are fillers in these forms, so the PAO and DDO codes and registration numbers are
  neither written nor asked for (the TDS details' note says so; mock `tds.details-government`).
  A book adjustment writes challan field 13 "B", the Form 24G receipt number in 15, the DDO
  serial number in 17 and no minor head in 23; a challan writes "C" and minor head 200. Noted
  from the sheets: field 68's remark still reads "value in the field no. 37 of challan/ transfer
  voucher details is Y", words kept from Form 26Q (these challan records have 30 fields; the mode
  is field 13). Protean's sample files (140RQ1.txt and 143.txt) are each a State Government (S,
  State 04) by book adjustment with challan field 17 empty, and the Form 143 sample has no AIN;
  field 17 is marked optional but "Applicable to both Govt and Non Govt, Non-Nil statements" and
  field 68 is "Mandatory" for these offices, so both are asked, as for Form 144 (round s62). The
  section codes that field 13 ties to mode C (1059, 1034, 1038, 1061: benefits and winnings in
  kind, virtual digital assets) are never written. Sources: Protean's "File Format for Form
  Number 140 Q1 to Q4 Version 1.2" and "... 143 ..." (sheets titled Version 1.1) and the sample
  files, linked from <https://tinpan.proteantech.in/downloads/e-tds/eTDS-download-regular.html>,
  read 2026-12-09. Tests: `ledgerly-tds/tests/s66_government_statement_act_2025.rs`,
  `ledgerly-api/tests/s66_government_statement_act_2025.rs`.
- **BUILT, PARTLY** (round s111) Form 138 for quarters 1 to 3 of a Government office: Central (section
  code 1003) and State (1001), by challan or book entry. **NOT BUILT** for statutory or autonomous
  bodies and local authorities: Annexure 2 of the format does not say their code.
- **DELIBERATE** (round s110, was FIX) the statement file of a non-resident collectee is refused:
  residence and permanent establishment are recorded, but no official source says whether Form 27EQ
  field 26 (Form 143 field 28) includes surcharge and cess (searched again 2026-12-21; unofficial
  guides disagree). **NOT BUILT** a correction statement: it has a format of its own, which could
  not be opened. Form 27Q and Form 144 are built (above).
  Round s68, a wrong figure closed: TCS on a sale to a buyer outside India was the section's rate
  alone. It now adds the surcharge by the buyer's kind and the year's amounts, and the 4% cess
  (Finance Act 2023, Finance (No. 2) Act 2024 and Finance Act 2025 s.2(8) and (12), Finance Act
  2026 s.3(9), (16) and (17), read 2026-12-18 at wm.incometaxindia.gov.in). The sale is refused
  until the buyer's surcharge answer for the year is recorded, and for: no PAN, a specified
  person, a lower-collection certificate, goods under s.206C(1H), an individual past Rs 2 crore
  and dates from 1-4-2027. The permanent-establishment answer is recorded and written (27EQ field
  32, Form 143 field 13), but the file of such a buyer is still refused: the formats do not say
  whether 27EQ field 26 (Form 143 field 28) holds the rate with surcharge and cess, the question
  open for Form 27Q above. A voucher saved before this round is refused in the file until it is
  saved again. Round s69: the buyer's TCS role form asks both answers (mock `tds.tcs-role` and
  `tds.tcs-role-abroad`), the surcharge one for the financial year of the screen's date; another
  year's is set with `ledgerly tds --surcharge-year`. The form shows them for every buyer and says
  they are read only for one outside India. Captures of the two states are not made yet. Tests:
  `s68_tcs_non_resident.rs` in ledgerly-tds and ledgerly-api, `s69_tcs_role_abroad.rs`.
  Round s63: a wrong value is closed. The row builder wrote every TCS collectee as resident, so a
  buyer whose address names another country was filed with 27EQ field 31 (and Form 143 field 11)
  "N". A TCS row now takes its collectee's residence from the buyer's address as the file is
  made (the TCS working keeps none): outside India is refused with the buyer's name, since field
  32 (permanent establishment in India, mandatory with "Y") is not recorded; a country not on
  the list is refused; India or no country stays "N". The collectees' confirmation does not
  override the address. Recording the permanent-establishment answer and writing "Y" was FIX until
  round s68
  (`ledgerly-api/tests/s63_tcs_collectee_abroad.rs`; 27EQ v6.9 `File Format_R` rows 193-194,
  tinpan.proteantech.in/downloads/e-tds/eTDS-download-regular.html, read 2026-12-08).
  Nothing else in the 27EQ collectee record turns on field 31 (fields 1-53 and Annexure 8 read).
  The product pages read (help.tallysolutions.com/create-tcs-masters/, /form-27eq/,
  /configure-specified-person-higher-tax-rate-under-section-206cca/ and
  /tcs-changes-in-budget-2020-tally/, read 2026-12-08) show no permanent-establishment field; the
  product carries residence in the buyer type ("Individual/HUF-Resident"), not the address. How
  the product records the answer for field 32 was not found, so writing "Y" waits for that.
  Also found: 1961 s.206CCA(3)'s proviso (wm.incometaxindia.gov.in/w/section-206cca-2, read
  2026-12-08) leaves out of "specified person" a non-resident without a permanent establishment
  in India. Coordinator ruling 2026-12-08: **FIXED (round s63)** a buyer whose address is
  outside India (or names a country not on the list) answered "specified person: Yes" for a
  year before 2025-26 is refused TCS (`Unsupported`, "TCS at the s.206CCA rate on a buyer
  outside India"), as TDS refuses s.206AB on a sum to a non-resident; it was collected at the
  higher rate as answered. The role form's hint says so (mock `tds.tcs-role` and `tds.role`).
  Answered "No", it is collected at the rate; a buyer in India answered "Yes" at the higher rate
  (`ledgerly-api/tests/s63_tcs_specified_abroad.rs`).
  Round s32 audit: the fields are in the file formats; recording them is our own feature, not a
  missing source; it waits for a round.
- **NOT BUILT** a director's remuneration row in Form 26Q: Annexure 2 of the 26Q sheet
  (version 7.8) lists no section code for 194J(1)(ba), so the row is refused (`Unsupported`), not
  given another section's code. Form 140 has one (1028) and writes it. Rechecked 2026-12-25: version
  7.8 still lists none.
- **DELIBERATE** a company buyer is collectee code 01 in Form 27EQ. The 27EQ sheet (version 6.9,
  Annexure 6) labels code 01 "Company, other than domestic company" while its validation column
  says "4th character of PAN is C"; the file validation utility checks the validation column, so
  a company PAN takes 01. Risk if the label were followed: a domestic company buyer would have
  no code and the file would be refused by the utility.
- **DELIBERATE** a limited liability partnership is deductor category F (firm): Annexure 4 of the
  sheets has no LLP category, and an LLP is a firm under the Act. Risk if built otherwise: a
  category the sheet does not list fails validation.
- **DELIBERATE** Form 27EQ field 21 (total value of purchase) is the row's amount: the sheet says
  only "Specifies the Total Amount of Purchase". For 206C(1H) it is the whole receipt, though
  the tax is on its part above Rs 50 lakh. Risk: the utility may expect only that part, or the
  year's purchases.
- **DELIBERATE** tax is rounded half up to the paisa on each bill; no rounding to ten rupees
  (s.288B speaks of the amount payable, not each deduction).
- **Built (s111)** the shape of a TAN (observed in the File Validation Utility 9.5), a BSR code of
  seven digits and a challan number of one to five (Protean's instructions to deductors), checked on
  entry; a stored value is kept until it is changed. **NOT BUILT** the TAN's check letter: how it is
  worked out is unpublished.
- **DELIBERATE** the deductor details and the ledger roles are stored as company settings, so the
  XML export does not carry them. Risk if built without a source for the importing program's TDS
  tags: a company read back could deduct on a ledger under a wrong nature or deductee type, at a
  wrong rate.
- **DELIBERATE** the deductee types are the statutory classes the rates depend on (individual or
  HUF, company, firm, other); the product's full list was not sourced. Risk if built: a finer type
  (a co-operative society, a local authority, a non-resident) mapped to one of these classes by
  guess would take that class's rate, and the deduction would be wrong.
- **DELIBERATE** under the 2025 Act, professional and technical fees share one Rs 50,000 threshold
  in Sl. 6(iii); when the year's bills of both natures together cross it and it is not clear
  which bill is taxed, the working is refused (`Unsupported`), not guessed.
- A ledger's TDS or TCS role is altered in the app (S27): the "Company and ledgers" tab lists
  every ledger by name with its role, and Enter opens its role form (mock `tds.role`), where the
  role and the deductee type or nature are chosen from lists and Ctrl+A saves it. The deductee's
  lower-deduction certificates and a buyer's declaration are kept (`Api::alter_tds_ledger_role`).
  The certificates themselves are still recorded with `ledgerly tds ledger` only.
- Challan reconciliation (S27; help.tallysolutions.com/tds-outstanding-challan/, read 2026-11-30):
  the Challans tab (5) lists the stat payments whose challan is not filled, F8 shows every
  payment, Enter opens the challan form of one (BSR code, challan number and date, cheque or
  demand draft number and date) and Alt+R saves it (mock `tds.challans`,
  `tds.challan-reconcile`). `ledgerly tds challans` lists them and `ledgerly tds challan` takes
  `--cheque` and `--cheque-date`.
- The TCS working card on a sale (S27): Alt+T on the sales invoice (accounting invoice or as
  voucher) shows the engine's TCS working of the invoice as the GST engine made it, party line
  included: provision, nature of goods, buyer and rate, the sale (GST included, the amount
  payable) and the tax, and the lines saving posts (mock `sales-invoice.tcs`). On an item
  invoice the engine refuses TDS or TCS (worked out on ledger lines only) and the card shows that
  refusal. The card needs a company with GST: a sale in a company without GST is refused by the
  invoice screen (a separate invoice gap, not a TDS one).
- The app's stat payment lists every bank to pay from ("Paid from"), and a click chooses one; the
  details tab's deductor type and office are lists too (S27).

## Payroll (`payroll.*`, `ledgerly payroll`, card s26)

Sources, all read 2026-11-30, are cited on each rule in `crates/ledgerly-payroll`:
- the accounting product's payroll help (help.tallysolutions.com/tally-prime/payroll/ and its pages on masters, attendance, payroll vouchers, auto-fill, statutory payroll and the payroll reports);
- the Code on Social Security 2020 and the EPF, EPS and EDLI Schemes;
- S.O. 5109(E) and the EPFO wage ceiling circular of 25/28-09-2026 (Rs 25,000 from 17-09-2026);
- the ESI (Central) Rules 2026, rule 51;
- egazette.gov.in is not used (its certificate could not be verified, 2026-11-30 and 2026-12-25), so G.S.R. 525(E), 527(E), 847(E) and 890(E) of 2026 are not sources of any figure. The sources of round s111 are listed in `docs/research/2026-12-25-s111-sources.md`;
- the Maharashtra, Gujarat and West Bengal professional tax schedules, and (read 2026-12-01) the Karnataka professional tax FAQ and the Telangana schedule;
- the Income-tax Act 2025 as amended by the Finance Act 2026 (s.202 slabs, s.156 rebate, standard deduction, cess).

The screen's figures are the engine's: the reports read the workings stored on the posted payroll vouchers and are not worked out again.

- Professional tax also covers, since round s110 (India Code, read 2026-12-21): Karnataka from April 2023 (Rs 300 each February from 2026), Telangana from June 2014, Andhra Pradesh from March 2021, Nagaland from February 2013, and Assam from November 2014 to March 2025. Delhi and Uttar Pradesh are nil for 2026-27, which is inferred from the heads of tax in PRS analyses of their budgets, not from a statement of law; Since round s111 (read 2026-12-25), Tripura from November 2018 to December 2023, and nil for Odisha from April 2026, Himachal Pradesh and Haryana; Rajasthan, Chhattisgarh, Uttarakhand, Goa and Jammu and Kashmir stay refused.
- Professional tax for Karnataka and Telangana (read 2026-12-01). Karnataka, from the Commercial Taxes Department's FAQ (<https://ptax.karnataka.gov.in/ptemployer/FAQ>): a monthly gross below Rs 25,000 is exempt from 1-4-2023; Rs 25,000 and above pays Rs 200, and Rs 300 in February 2026 (the page's notice, Notification DPAL 08 SHASANA 2025 of 15-04-2025). Telangana, from the Act's First Schedule entry 1 "as amended upto date" (<https://www.tgct.gov.in/tgportal/AllActs/APPT/APPTSchedule.aspx>): up to Rs 15,000 nil, Rs 15,001 to Rs 20,000 Rs 150, above Rs 20,000 Rs 200, each a month.
- **NOT BUILT** these professional tax cases, each refused (`Unsupported`):
  - Karnataka before 1-4-2023.
  - Telangana before June 2014 and Andhra Pradesh before March 2021. Missing source: the commencement of Act 12 of 2013.
  - West Bengal from October 2026: Notification 1607-F.T. of 16-9-2026 is reported to replace the slabs and could not be opened. Tried again 2026-12-25: both State sites refuse the connection.
  - Nagaland at Rs 9,000 to below Rs 12,000: the Act as printed gives "1870 per mensem", plainly a misprint.
  - Assam from April 2025, and a wage of exactly Rs 15,000 (the reading does not say which slab holds it): the official rate page (<https://tax.assam.gov.in/content/professional_tax.html>) gives slabs from 15-10-2014 (up to Rs 10,000 nil; to Rs 15,000 Rs 150; to Rs 25,000 Rs 180; Rs 25,000 and more Rs 208). Secondary sources (payroll vendors' pages found by search, 2026-12-01) report notification eCF No. 169350/124 revising the slabs from 1-4-2025, which that page does not show. The notification is on tax.assam.gov.in (No. 139 169350-124 Dated 01-04-25.pdf), not reachable on 2026-12-25.
  - Tamil Nadu: the tax is levied half-yearly by each local body on the half-year's income; only Greater Chennai Corporation's table was read (<https://chennaicorporation.gov.in/gcc/department/revenue/>, from the second half of 2024-25). The employee records a state, not a local body, and the pay head's Period choice is not built (see the pay head line below), so Chennai's table cannot be applied without risking a wrong number elsewhere in the state.
  - Odisha before April 2026: its page (<https://odishatax.gov.in/professional_tax.php>) gives no rule for which month is the last, nor for estimating the year's income.
  - Jharkhand: the Act's schedule (Jharkhand Tax on Professions, Trades, Callings and Employments Act 2011, linked from <https://ctax.jharkhand.gov.in/web/10231/professional-tax-acts>, read 2026-12-01) gives annual bands (up to Rs 3 lakh nil; to Rs 5 lakh Rs 1,200; to Rs 8 lakh Rs 1,800; to Rs 10 lakh Rs 2,100; above Rs 2,500, each a year), deducted from the monthly salary. The copy is the 2011 Bill, and it does not say how the year's tax is split over months or how the year's salary is estimated. Missing source: the in-force schedule and the monthly deduction rule.
  - Tripura from January 2024: <https://taxes.tripura.gov.in/profession_rules> links a 2024 notification that was not read; the host was not reachable on 2026-12-25.
  - Rajasthan (rates rescinded from 1-4-2004) and Chhattisgarh (employees exempt from 1-4-2008): each Act stands, and a later notification was not ruled out.
  - Meghalaya: rates are set by State notification since Act 15 of 2022; the notification was not read.
  - Kerala: the tax is levied half-yearly by each local body; the only official document read is a Kerala State Audit Department training deck (<https://ksad.kerala.gov.in/wp-content/uploads/2024/11/ProfessionTax.pdf>), not a schedule. Missing source: the local bodies' schedules and the Period deduction.
  - These were tried on 2026-12-01 and could not be read: Bihar <https://www.biharcommercialtax.gov.in/bweb/download/schedule/PT_Schedule.pdf> (certificate not verifiable); Sikkim <http://www.sikkimtax.gov.in/wp-content/uploads/Professional-Rate-of-tax2.pdf> (self-signed certificate); Madhya Pradesh <https://mptax.mp.gov.in/mpvatweb/download/home/MPCTD_Registration_Checklist&_Rates.pdf> (certificate not verifiable); Manipur <http://manipurvat.gov.in/professionaltax.asp> (expired certificate); Punjab <https://psdt.punjab.gov.in/docs/FrequentlyAskedQuestionApproved.pdf> (certificate not verifiable); Puducherry <https://lad.py.gov.in/sites/default/files/ladprofessionaltaxrules.pdf> (certificate not verifiable). Read 2026-12-25 and not enough: Punjab (due only when yearly taxable income passes the tax limit), Manipur and Mizoram (yearly tax, no monthly rule), Sikkim (Act of 2006; commencement and later rates not read). Each is refused.
  - a Gujarat employee who leaves inside a month on wages above Rs 12,000, and a Maharashtra employee whose gender is not recorded.
- **NOT BUILT** these ESI cases:
  - wage months before June 2026: the 1950 Rules on India Code are older than the 2019 amendments,
    whose words were not read;
  - low pay from piece rates, typed amounts or mixed daily rates, when the rates do not show
    whether the average daily wage is above Rs 176 (the limit is from ESIC's page; the notification
    was not opened);
  - wages above the ceiling when nothing recorded shows that the employee was covered earlier in
    the contribution period.
- **NOT BUILT** these PF cases:
  - wage months before December 2025;
  - in September 2026, an existing employee who joins the fund or the pension scheme on the 17th,
    and a joiner or leaver whose wages may reach the ceiling of the part month
    (EPFO FAQ Q7
    scenarios A and B);
  - a member outside the pension scheme on wages up to Rs 25,000 from
    17-09-2026, until that is confirmed on the employee: G.S.R. 847(E), which is
    reported to bring such members in, could not be read on a site whose certificate verifies;
  - PF below the ceiling, and ESI, when exclusions above half
    of the pay would have to be added back to wages (Code on Social Security 2020 s.2(88));
  - a member of EPS aged 58 or over, and the month in which anyone not shown to be outside EPS
    reaches 58 or 60: no text saying what ends the pension contribution could be read on a site
    whose certificate verifies;
  - contributions on wages above the ceiling.
- **NOT BUILT** these income tax cases, each refused:
  - tax years before 2025-26 and after 2026-27;
  - non-residents;
  - an employee without a PAN whose average rate is below 20%, or whose tax a
    rebate makes nil;
  - the regular regime without a date of birth, on income above Rs 2,50,000;
  - exemptions other than HRA for 2026-27 and on-duty travel and conveyance, and deductions other
    than s.123, 124(3), 126, 129 and the employer's NPS (round s111);
  - the employer's NPS contribution above 10% in the regular regime while the TDS details do not
    say who the employer is, or where it
    may pass Rs 7,50,000 together with PF; and Form 16, 24Q and Form 138 with one;
  - reimbursements and earnings marked not taxable, unless their component is travel or conveyance
    on duty.
- **NOT BUILT** employee categories: the help's category page (read 2026-12-25) gives a name and two allocation options, and no field that places a group in a category.
- **NOT BUILT** the auto-fill's "User Defined" process, the VPF column of the PF statement (Ledgerly has no voluntary PF pay type), and the ESI statement's "Fixed Wages" column: the help does not say which pay heads it holds.
- The salary tax payment, its challan and the Form 138 (24Q) statement file for quarters 1 to 3 of 2026-27 (S26; screen: Income tax tab, key 6; CLI: `ledgerly payroll salary-tax-pay`, `salary-challan`, `salary-challans`, `form138`). Alt+C posts a payment voucher that debits the income tax pay head's ledger and credits the bank with the tax still pending on the payroll vouchers of the period (`Api::salary_tax_payment_draft`); Enter types the challan counterfoil on it (BSR code, challan number and date, interest and fee as the challan shows them). The challan is kept apart from S27's TDS stat payment, so Form 26Q/140 and its challan reconciliation never see salary tax. Ctrl+E writes the file from Protean's `Form Number 138-24Q - Q1 to Q3_22072026.xlsx` (version 1.1, read 2026-12-01), laid out by S27's writer (`ledgerly_tds::statement`): one DD row per payroll voucher per employee, under the challan that paid it (the legacy Form 24Q sheet v6.3 says at its PAN reference field that "A deductee may have multiple entries in a Statement"); a row's quarter is its voucher date; the date of deposit (DD field 29) is the challan date. Employees with salary and no tax in the quarter are left out of the file and named on screen.
- **NOT BUILT** the Q4 file of Form 138 (with Annexure II, the salary details of the year): refused. Missing source: the Q4 layout of Form 138; the format read is "Form Number 138 (24Q) - Q1 to Q3", and the legacy Q4 sheet (24Q v7.5) is the 1961 Act's Form 24Q, whose Annexure II is not taken as Form 138's. Rechecked 2026-12-25: Protean's page says "Expected to be released soon".
- **NOT BUILT** these Form 138 cases, each refused (`Unsupported`) with its reason: a challan that deposits a fee (CD field 25 reads both "fees allocation" and "value as provided in field no. 11", the penalty, so the fee cannot be placed); a row with an earning not marked taxable, or a reimbursement, loan or gratuity (DD field 20, "the Amount paid to Employee", is not settled for them); tax not paid by exactly one salary challan, or a payment whose counterfoil is not entered; a statutory or autonomous body or a local authority (its section code); and a date after the day the file is made (general note 7). DD field 29's type column reads DECIMAL 7 while its remark asks for DDMMYYYY; the remark is followed.
- **DELIBERATE** Form 16 data is refused until the salary for March 2027, or for the month an employee leaves, is posted. Part B of a part year would be a projection, not the year's figure. A month between with pay due and no salary posted, or a salary voucher dated outside the tax year, is refused too (round s110).
- **DELIBERATE** (round s110) a salary revision or a slab revision dated inside a month is refused, and so is recovering more of a loan or an advance than its ledger shows (the whole ledger, not each employee's part).
- **DELIBERATE** EDLI and PF admin charges are company figures in the rule pack: the payroll statement of those heads is refused, not split by employee.
- **DELIBERATE** a statutory pay head (PF, EPS, EDLI, admin charges, ESI, professional tax) must use the statutory calculation, and an income tax head the income-tax slab, so the rate always comes from the rule pack. A pay head that gives such a type any other calculation, such as typed slabs, is refused when it is saved.
- The Masters tab (key 7) lists, creates, alters and deletes the units (work), employee groups and attendance/production types, with the fields of the help pages (read 2026-11-30): <https://help.tallysolutions.com/create-payroll-units-tally/>, <https://help.tallysolutions.com/payroll-create-employee-group-master-tally/> and <https://help.tallysolutions.com/create-attendance-or-production-types-payroll/>. A delete of a master in use is refused with what uses it.
- The payroll settings are the Masters tab's first kind: listed read-only, altered with Ctrl+Enter, and recorded with Ctrl+Enter on a company that has none. The form has the help's statutory sections (<https://help.tallysolutions.com/enabling-payroll-in-tallyprime-tally/>, read 2026-11-30): Provident Fund (company code, company account group code, company security code), Employee State Insurance (company code, name of the ESI branch office) and National Pension Scheme (corporate registration number, corporate branch office number), with Ledgerly's PF rate and professional tax registration. Its income tax section shows the company's TDS details (TAN, deductor type, person responsible and designation, then the TAN registration number, income tax circle/ward, branch/division, son/daughter of and the person responsible's PAN, each named "not recorded" when empty) read-only and points to the TDS and TCS screen, where they are recorded once.
- **NOT BUILT** "Standard working days per month" in the ESI section. The help says it sets the daily wage and the monthly gross for ESI, the calendar period being used when it is blank. The ESI source the engine cites, rule 2(g) of the Social Security (Central) Rules 2026 (average daily wages), does not say how a standard number of working days changes the ESI wage. Missing source: how standard working days change the ESI wage under the 2026 rules.
- The employees are the Masters tab's fifth kind: listed by name with the group, number, designation and date of joining, created with Alt+C and altered with Ctrl+Enter. The form follows the help's sections (<https://help.tallysolutions.com/payroll-create-employees-tally/> and <https://help.tallysolutions.com/create-employees-with-statutory/>, read 2026-11-30): name, Under (Primary or a group, picked), date of joining; general information (employee number, designation, location, gender, blood group, date of birth, address); "Provide bank details" with A/c No., IFS code, bank name, branch and transaction type; statutory details (PAN or PANAPPLIED, PANINVALID, PANNOTAVBL; Aadhaar; UAN; PF number; EPS account number; date of joining for PF; ESI number; ESI dispensary name; PRAN; applicable tax regime). The form also has the engine's fields that change a figure and that the help pages do not show (member of EPS, date of joining for EPS, confirmed outside EPS after 17-09-2026, person with disability for ESI, professional tax state, resident in India), each picked and never assumed, and the separation fields (date of resignation, reason for leaving, PF date of relieving). The API checks the employee and the form shows its refusal; an untouched alter keeps every field.
- The tax regime choices are "Tax regime under section 202" and "Regular tax regime": the same two regimes as the help's, worked by the engine under the Income-tax Act 2025, where the regime is section 202. The help names the first "Tax Regime U/s 115BAC", its section in the Income-tax Act 1961. Only the citation differs, so this is a note, not a gap.
- Previous employment is a section of the employee form since round s111: tax year, salary and tax. The help's own layout is not sourced.
- **NOT BUILT** the employee's contact details and passport/visa details. Missing source: the help pages read do not cover these sections.
- The screen shows the reports and posts the auto-fill's draft for salary or for the PF, ESI or NPS contribution (a click on the "process for" box steps the process, F4 the group). It opens on the open period's month while a group has no salary posted for it, else the month after; its From and To take the period the user types, as the payroll Autofill's "From (blank for beginning)" and "To (blank for end)" (<https://help.tallysolutions.com/salary-process-tally/>, read 2026-11-30), Enter processing it. The engine processes one calendar month at a time and refuses any other period with its reason (`Api::payroll_draft`), shown in place of the figures; the voucher is dated the To. Since round s110 it takes the payroll ledger (Alt+L) and the As User Defined Value amounts of each employee. Since round s111 it takes a voucher date and a narration. **NOT BUILT** there: Sort by, and the mode of payment when a bank ledger is credited.
- **NOT BUILT** a blank From or To on the process tab: the page says only "blank for beginning" and "blank for end". Missing source: which beginning and end a blank stands for (the books', the tax year's or the period's); a blank date is refused.
- The attendance tab (key 3) lists the period's attendance vouchers (number, date, number of lines, narration) beside the attendance sheet, creates one with Alt+C, alters one with Ctrl+Enter and deletes one with Alt+D, after Y. The voucher follows <https://help.tallysolutions.com/create-attendance-or-production-vouchers-payroll-tally/> (read 2026-11-30): the date, then per line the employee and the Attendance/Production Type, each picked from a list, and the Value with its unit (days, or the production type's unit), then the Narration; Ctrl+A saves. Ctrl+F opens Autofill on a new voucher with the help's fields in its order: Type of transaction (Attendance Autofill), Voucher Date (the voucher's, which opens on the last entry date), Employee/Group, Attendance/Production Type, Default Value to Fill and Sort by (Employee Name or Employee Number). As in the help, Autofill is not available in alteration. The number of a new voucher is the API's. Nothing on the form is added up; the attendance sheet's totals are the engine's. The palette row "Create attendance voucher" opens a new voucher.
- **DELIBERATE** an attendance voucher dated in the month of a posted payroll voucher (salary or a PF, ESI or NPS contribution) that worked one of its employees is neither altered nor deleted, and no new one is saved for such an employee in that month: the posted pay would no longer agree with the attendance it was worked from. The API names the posted vouchers (`Api::put_attendance_voucher`, `Api::delete_attendance_voucher`); cancel them first. A save that changes only the narration, or nothing, is kept. The help does not say what happens to processed salary when its attendance changes.
- **DELIBERATE** Autofill replaces the voucher's lines with the filled ones, whose values stay editable. The help does not say whether Autofill adds to the lines or replaces them. Adding would risk a wrong number: a line already typed for an employee and type would stay beside the filled one, and the engine adds both values to that employee's attendance for the month, so the salary would be worked on twice the days.
- **NOT BUILT** the Employee Category field of Autofill (attendance and payroll): it picks an employee category, and employee categories are not built (see the employee categories line above). Missing source: the same, how employees are placed under a category and how its allocation works are not in the help pages read; the payroll Autofill page (<https://help.tallysolutions.com/salary-process-tally/>, read 2026-11-30) says only that the field is enabled once employees or groups are created under a category.
- The pay heads are the Masters tab's sixth kind: listed by name with the pay head type, Under and calculation type, created with Alt+C, altered with Ctrl+Enter and deleted with Alt+D. The form has the fields of the help pages in their order (<https://help.tallysolutions.com/earnings-pay-head-with-calculation-type-as-attendance-payroll/>, <https://help.tallysolutions.com/professional-tax-deduction-pay-head-tally/>, <https://help.tallysolutions.com/payroll-create-loans-and-advances-pay-head-tally/>, <https://help.tallysolutions.com/payroll-employers-eps-contribution-pay-head/> and <https://help.tallysolutions.com/payroll-create-gratuity-pay-head-tally/>, read 2026-11-30), each choice picked from a list. As in the help, the pay head's ledger (Name and Under) is created and altered with it: the API checks the pay head first and writes both in one audited change, so a refused pay head leaves no ledger. A delete is refused while salary details, another pay head's formula or a posted payroll voucher uses the pay head. A statutory pay type whose rates the law fixes (PF, EPS, EDLI, admin charges, ESI, professional tax) shows the rule pack's statement in place of the slabs, and only what the figure is worked on is chosen. The registration number and the name to be displayed in payslip are recorded; the pay slip shows the payslip name.
- **NOT BUILT** calculation periods other than Months and Days. The attendance page lists the period "such as Days, Months, and so on" and the form offers Months and Days, the two the engine works. Missing source: no page read says what the other periods are or how a period changes the amount.
- **NOT BUILT** the professional tax pay head's choice of Month or Period. The PT page says a Period-based deduction is worked "once every six months, as applicable in Tamil Nadu"; the rule pack deducts monthly for every state it holds (Maharashtra, Gujarat, West Bengal, Karnataka, Telangana, Andhra Pradesh, Nagaland and Assam; nil in Delhi and Uttar Pradesh). Tamil Nadu's tax is set by each local body (only Greater Chennai Corporation's half-yearly table was read, see the professional tax lines above). Missing source: the help does not say in which month of the half-year the Period deduction is made or on which months' salary it is worked.
- The income tax component (taxable, HRA, on duty) and calculation basis of an earning are built (round s111). **NOT BUILT** the help's full component list, which is not in its text.
- **NOT BUILT** the gratuity pay head's Gratuity Period screen and the gratuity calculation (rechecked 2026-12-01). The help page (<https://help.tallysolutions.com/payroll-create-gratuity-pay-head-tally/>) and the older release's pages (<https://help.tallysolutions.com/article/Tally.ERP9/Payroll/Creating_Gratuity_Pay_head.htm> and <https://help.tallysolutions.com/docs/te9rel49/Payroll/Creating_Gratuity_Pay_head.htm>, read 2026-12-01) name only "Slab Rate details for Gratuity Calculation"; the screen's fields (the period bands, days of salary per year, divisor) appear only in screenshots, and its text names no divisor, rounding or ceiling and does not say which salary the gratuity is worked on (the last drawn salary, or the earnings marked "Use for gratuity"). The statute, the Code on Social Security 2020 Chapter V in force from 21-11-2025, was not readable (indiacode.nic.in, labour.gov.in and incometaxindia.gov.in answered 403; esic.gov.in's copy of the Code is a PDF). Missing source: the slab screen's fields and how the help turns them into an amount, or a readable text of the Code's gratuity section and its rules on wages and the ceiling. Salary details refuse a gratuity pay head, since no payroll voucher would hold it (round s110).
- **NOT BUILT** "Not Applicable" as an attendance pay head's attendance type: the help lists it but does not say how such a head is worked out, so the form offers only the recorded attendance types. Missing source: how the help works an attendance pay head with no attendance type.
- The salary details are the Masters tab's seventh kind: one row per revision (the owner, group or employee, Effective From and the number of pay heads), created with Alt+C, altered with Ctrl+Enter and deleted with Alt+D. The form follows <https://help.tallysolutions.com/define-salary-structure-for-employees-and-employee-groups/> (read 2026-11-30): the employee group or employee, Effective From, then one line per pay head with a Rate where the calculation type takes one (flat rate, on attendance, on production; the help skips it for "As User Defined Value" and "As Computed Value"). End of List removes a line, Alt+Up and Alt+Down move one, and a new revision copies another owner's latest lines or starts afresh. No amount is shown on the form: the engine works the salary when it is processed. "Define salary details" (Yes/No) on the employee group and employee forms opens the owner's salary details after the save: its latest revision, or a new one. The API checks the lines and the form shows its refusal; an untouched alter keeps every line. A revision is not deleted while a posted payroll voucher pays an employee it covers for a month ending on or after its Effective From: a voucher does not record which revision it was worked from.
- **NOT BUILT** the help's order of the read-only labels of a salary details line; they are shown in the order Per, Pay Head Type, Calculation Type, Computed On. Missing source: the page's text names only Name, Effective From, Pay Head, Rate and the calculation type; the line's columns are shown only in its animated images (Define-salary-of-employee), whose layout is not text that can be read. Per is Month for a flat rate (the engine pays it for the month whatever the attendance), the attendance pay head's period, or the production type's unit.
- **DELIBERATE** the order of the lines is checked when salary details are saved, not when the salary is processed (`Api::put_salary_details`): (a) a pay head on a formula comes after the pay heads it adds or subtracts; (b) a pay head on the PF gross comes after a PF Account pay head worked on another base; (c) a pay head computed on the current earnings total comes before the deduction and contribution pay heads (the help's prerequisite 5); (d) the ESI contribution comes after every earning and employee deduction (prerequisite 6). Rule (c) leaves out the statutory pay heads, whose rates the rule pack fixes: the help's own order puts the ESI contribution, computed on the current earnings total, after the deductions (prerequisite 6), so applying (c) to it would refuse the order the help asks for. The engine works the lines in their order, so (a) and (b) keep it from adding amounts not yet worked.
- Note (round s26, cp5): the cp5 brief assumed the API already refused a wrong order of salary details lines; it did not. The four rules above were added to the API in cp5, test first.
- **NOT BUILT** a compound unit as a production type's unit. A production type picks a simple unit by its symbol: the help page on units does not say how a compound unit is named, and the page on attendance/production types does not say whether a type can count in one. A compound unit is recorded and listed with its first unit, conversion and second unit, and has no symbol of its own.
- **NOT BUILT** the period type of an attendance/production type: the help page shows the field but does not list its values, and the engine has no such field.
- **NOT BUILT** a check of attendance figures against a unit's number of decimal places: the help page records the number but does not say what happens to a figure with more places.
- **DELIBERATE** Multi Create of employees (Alt+H) asks for more than the help's three columns (Employee Name, Under, Date of joining): each row also has a PAN column, and the four choices that change a figure (Member of EPS, Person with disability (ESI), Applicable tax regime, Resident in India) are picked once in the header for every row, unpicked to start. The engine refuses an employee with no PAN or marker (PANAPPLIED, PANINVALID, PANNOTAVBL), since the income tax deduction is worked only for an employee who furnished a PAN (`PanEntry::furnished`), and refuses to assume the four choices, since each changes a deduction or the tax; defaulting them would risk a wrong number. The help itself says that with the statutory feature on "you will need to enter the relevant details while creating the employee master" (<https://help.tallysolutions.com/payroll-create-employees-tally/>, read 2026-11-30). Every other employee field stays empty and is filled in on the employee's own form.
- **NOT BUILT** saving the accepted rows of a Multi Create batch when the engine refuses one. Ledgerly saves every row in one action or none, naming the refused row ("row 2: ..."). Missing source: the Multi Create help (<https://help.tallysolutions.com/payroll-create-employees-tally/> and <https://help.tallysolutions.com/payroll-create-employee-group-master-tally/>, read 2026-11-30) says only "Press Ctrl+A to save the master"; it does not say whether rows are saved one by one or what happens to a row with an error.

## Skeleton loading (`*.loading`, `home.loading-unnamed`, `ai.home.loading-unnamed`, `ask.gate-reading`, `backup.updates-reduced-motion`, round s28)

- Every wait on the books, a report, a list or the AI tier draws a skeleton shaped like the screen (a table's header and rows, a form's fields, the Home cards, a card's lines) with a band that sweeps across it every 1.4 s, as the mock's `.skel` gradient does. The blocks carry no digits, amounts or words; each skeleton is one accessible node named "Loading <screen>". Captures rest the band at the mock's settled phase (centre at 40% of the window).
- **BUILT (round s31)** a capture of `start.opening` (the company file opening from the start screen): the capture tool holds file jobs (`ledgerly_app::shell::hold_file_jobs`; the job does its work but keeps its answer until the shot ends), so the Start screen stays on its opening state. UX review F-28 confirmed on it: nothing of the Start list stays, the company chip is a skeleton chip and the key bar is "Opening the company". The skeleton is the Home skeleton under a clock status line (`home::draw::opening`), the same one `home.loading` captures.
- **DELIBERATE** Reduce motion stops the skeleton's own repaints, and a screen waiting on the worker or a file job polls its answer every 250 ms instead of every frame (`skeleton::poll_repaint`): the worker does not wake the window, so a wait still has to look. The blocks are drawn still on those frames, so nothing moves. A frame asked for because something just changed (a key, a focus move, a reply that just arrived, a layout that settled) still comes at once.
- **DELIBERATE** the Reduce motion switch is on Backups and updates, Updates tab (key M), and in the palette: the app has no appearance settings page; the theme is switched from the title bar and the palette.
- **FIXED (round s32)** the app's `audit.loading` capture opens the Edit log tab, as the mock's state: the screen opens from the palette, the Edit log tab is clicked, and its read waits behind the held worker, so the capture shows the Edit log's table skeleton (`ui_snapshots.rs`, `audit.loading`).
- The company chip while the books are read (`sales-invoice.loading`, `home.loading-unnamed`): it names the company being opened, with its financial year, as the opener read them from the file (`recent::open_and_name` on the file job's thread, or the company setup just wrote), never from the Start list, which may be older. With no name known (an open with no list folder through the sign-in, the welcome screen, or a file whose company could not be described) it is a skeleton chip, still the F3 button, named "Loading the company name", and the lock chip is hidden. It says "No company open" only when none is open or opening.
- The AI chip while a company opens (`ai.home.loading-unnamed`): when another company is handed over, its AI tier is dropped with its books, and the chip is a skeleton chip (the neutral "off" look, named "Loading the AI setting") until the new company's tier is read, so the previous company's tier is never shown for it. An ordinary save re-reads the tier without the skeleton: the company has not changed. A build with AI turned off keeps "AI off", which is not company data.
- While a company file opens on the Start list or in the setup wizard (`start.opening`, before the company is handed to the worker; UX review F-28), nothing of the screen or the company before stays: the company and AI chips are skeleton chips, the lock chip is hidden, and the key bar is named "Opening the company" with only the shell's keys (and Esc Back on a switch, which leaves the open). The wizard's "New company" chip and step keys, and the Start list's keys, come back only if the open fails.
- **DELIBERATE** the `sales-invoice.loading` capture takes the books away after the invoice opened; the harness keeps the company's name and year for the chip from those books, as an open from the Start list leaves them.
- **DELIBERATE** the form screens draw the mock's page head and card of fields and item lines; their subtitles are not shown while waiting: the invoice's subtitle says whether GST is worked, which the app knows only from the books, so showing it early could state the wrong mode.
- **DELIBERATE** `home.loading-unnamed` draws the Home skeleton with no page head, as the mock's state does: the head of `home.loading` names the company, which is not known here.
- **DELIBERATE** waits that are not loading keep their words: writes and checks in progress ("Saving...", "Checking..."), the GST returns' "Not loaded for this period yet." (a period not asked for, not a wait) and the masters' open bills note before they are asked for. A skeleton there would claim a load that is not happening.

## UX review (s29), navigation and keyboard (`claude-tmp/ux-review/REPORT.md`, round s29 nav)

Where the review's recommendation touches behaviour, the product's documented behaviour wins; each such case is listed here. Pages read 2026-12-01.

- **DELIBERATE (product over review, F-06)** which ledgers a field lists. The review asks only for ranking and the group on each row; the product's help also limits the lists, so ours do too:
  - party of a sales or purchase invoice: Sundry Debtors, Sundry Creditors, Cash-in-Hand and Bank Accounts ("Select Cash or Bank for cash sales and the party name for credit sales", <https://help.tallysolutions.com/sales-of-goods-services/>);
  - sales or purchase ledger: the ledgers whose "Inventory values are affected" is on (<https://help.tallysolutions.com/tally-prime/accounting-and-inventory/accounting-faq/>). Our masters keep no such option, so the Sales Accounts or Purchase Accounts group stands for it;
  - Particulars of a payment, receipt or journal: every ledger but Cash and Bank ("Cash or Bank ledger does not appear for selection by default under List of Ledger Accounts", <https://help.tallysolutions.com/tally-prime/accounting/payments-and-receipts-tally/>).
  A ledger a field does not list at first is offered after the usual ones once something is typed, except that a sales or purchase ledger field never offers cash, bank, party or tax ledgers (round s110, our own choice) ("start typing Cash or Bank to see the ledger options", same page). The product's "Show More" button is not built; typing does the same.
- **DELIBERATE (look, F-06)** the ranking: exact, starts with, a word starts with, inside, letters in order; within one, the shorter name first ("sal" lists Sales before Salaries). One ranking (`ui::rank`) serves ledgers, items, states, company types, groups and the master lists.
- **DELIBERATE (product, F-03)** Enter on the last field of a master form asks "Accept?": Enter again saves, Esc goes back to the form. Ctrl+A saves at once. No help.tallysolutions.com page describing the question was found (search, 2026-12-01); third-party guides to the product describe accepting a master with Yes at the end of the screen, and the coordinator's brief names it as the product's behaviour. Setup's company step continues on Enter at the last field, as the review asks: it is our wizard, with no counterpart in the product.
- **DELIBERATE (product over review, F-03)** Esc in a master form keeps its round-s9 meaning (leave the form, asking once if it holds changes; the product asks "Quit?") rather than the review's "first Esc leaves the field". In a pick field with its list open, the first Esc closes the list only. The other forms that take typing (bills of materials, price lists, budgets, currencies, TDS, payroll and the like) ask before Esc discards it too (round s110).
- **DELIBERATE (look, F-02, F-03, F-04)** one keyboard model for every form (`ui::form`): Enter next, Shift+Enter previous, Tab and Shift+Tab wrap inside the form, never out to the top bar. A refused Enter keeps the keyboard in the field it refused.
- **DELIBERATE (look, F-04)** the State pick matches the two-digit GST code and the name ("27", "Mah"). No source shows the product offering a type-ahead here; the review asks for it, and it changes no figure.
- **DELIBERATE (product over review, F-12)** the palette keeps Enter = open on top and Shift+Enter (and the Switch to key) = replace, for screens as well as records. The review asks that screens replace on Enter. The product's Go To returns to where it was opened and its Switch To does not ("Switch To is same as Go To ... However, user will not be able to go back to the previous place", <https://help.tallysolutions.com/tallyprime-faq/>). A sidebar click, which the product has no counterpart for, takes the review's rule: the tab goes to Home › that screen.
- **DELIBERATE (product, F-15)** a voucher key pressed on an open voucher (F5 on a journal) switches to that voucher type: at once when the voucher is untouched, after "discard?" when it holds entries. The product opens a type with its key on the voucher screen ("Alt+G (Go To) > Create Voucher > F5 (Payment)", <https://help.tallysolutions.com/tally-prime/accounting/payments-and-receipts-tally/>). The product carries what was typed into the new type where it fits; ours does not carry entries over, so it asks before discarding them. On an invoice, a stock journal, a stock note and a physical stock voucher the key opens the other voucher on top and leaves this one as it is (round s30: F5, F6 and F8 too).
- **DELIBERATE (product, F-03, round s30)** Alt+C on a voucher opens the master's own create form on top of the voucher, with the typed name in it; saving goes back to the field with the new master picked, and Esc goes back to the field with its text. It works on ledger fields, item fields and, in a stock item's form, on Under and Units: Alt+C is "To create another master on the fly while creating masters and vouchers" (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-05). The lists of a voucher end with a "+ Create" row, as the mock draws. The same key works on a voucher's godown box and on a stock note's party since round s110.
- **DELIBERATE (look, F-09)** Enter on a payment, receipt, contra or journal narration asks "Save? Enter yes · Esc no" (DESIGN.md section 4); Ctrl+A saves at once. No help.tallysolutions.com page describing an accept question at the narration was found (search, 2026-12-01).
- **DELIBERATE (look, F-16)** the palette lists letters-in-order matches only when nothing matches better: "trial" lists Trial Balance, not "Bill of materials". TB, BS and P&L find their reports.
- **DELIBERATE (look, F-35)** before a company is open the sidebar draws the rows that need one dimmed and disabled, with the hover text "Open a company first"; Keyboard map, AI and privacy and Company setup stay live, and the footer leaves out "Saved on this computer".
- **DELIBERATE (look, F-34)** the active sidebar row has the accent fill and a 3-point accent bar at its left; a focused row only the focus ring; hover its own fill.
- **DELIBERATE (look, F-07)** Esc on a sales or purchase invoice: an open list closes first; Esc on an empty line after the first leaves the line for the narration; "discard?" is asked only when the invoice was changed since it opened or was last saved, so a fresh invoice after a save closes on Esc. The product's own Esc on a voucher asks to quit; no help.tallysolutions.com page describing Esc on an empty line was found (search, 2026-12-01), so DESIGN.md section 4 ("the first Esc leaves the field") decides.
- **DELIBERATE (look, F-04, keys)** when Enter on setup's last field continues, the field gives up the keyboard at once, so a quick second Enter acts on the next step instead of being lost.
- **DELIBERATE (look, F-11)** an item line's empty Qty is outlined as an error only after the keyboard leaves the line, never on arrival.
- **DELIBERATE (look, s30)** every badge carries a glyph before its word, a neutral one a ring
  (DESIGN.md: "Status with an icon and a word"). The mock's `badge()` leaves the glyph out when it is
  given no icon ("Not imported" on the bank account chooser, "Manual" on Backups).

## UX review, content and numbers (round s29)

From `ux-review/REPORT.md`, the content, table and number findings.

- **One number system** (`ui/format.rs`, `report_view/text.rs`; pinned by `tests/s29_numbers.rs`).
  An empty value is an em dash. A zero balance is an em dash with no Dr or Cr (F-36): the
  product's help documents no zero display (Balance Sheet and Trial Balance F12 pages, read
  2026-12-01), so the look is ours and follows the review. Quantities take Indian grouping and
  keep their own decimals (F-38). A shown date reads "1 Dec 2026" (F-40); entry fields keep
  DD-MM-YYYY, and ISO dates in engine notes are rewritten to the same form.
- **Tables** (F-17, F-39, F-20): clipped cell text ends in "…" with the full text on hover;
  numeric headers are right-aligned; a selected row in high contrast gets a 2 px accent outline.
- **Layout** (F-19, F-18): content is at most 1200 wide and centred. Below 1024 wide the sidebar
  is the rail and page-head actions wrap under the title. Below 640 tall the line under the balance
  sheet is one 32 point line, its notes cut with "…" and whole on hover.
  Home, the sales invoice and the balance sheet have mock captures at 800 x 520 (`small.*`).
  Round s31 added app captures of the same three at 1920 x 1080 (`wide.*`, light theme, no mock
  state): the content stops at 1200 points and is centred (F-19 confirmed).
- **Release scope** (F-29, F-30, F-21): a Home tile the engine cannot fill shows a muted "—" with the
  engine's reason as its footnote (never red words); the chart says "Available in a later version"
  in muted text. AI and privacy is one
  card while the release has no assistant. TDS and Payroll with nothing set up show an empty state
  with one action; Process is disabled until payroll is set up.
- **Sidebar** (F-26): Books lists Trial balance, Profit and loss and Stock summary; Compliance lists
  TDS and Payroll. Since round s30 Books also lists Outstanding, and a row whose feature is off for
  the company is not shown.
- **Copy** (F-33, F-32, F-31): "engine" wording is gone from subtitles and notes ("GST is worked out
  as you type"); the mock invoice's "upload: v1.1" is gone; a GSTIN that fails its check says to
  re-check it against the registration certificate and never names the expected character.
  Backups shows the last backup first, Back up now is the primary action, and the scheduler
  command is under Advanced. Hindi strings for the changed copy are marked unsourced.
- **Setup** (F-11, setup parts): "Choose the state." sits under State, and a blank GSTIN keeps
  its own hint. A disabled Continue says why in one 12 pt muted line beside it: the step's first
  missing field, or "Fix the GSTIN first." when the GSTIN fails its check (its own message is
  under the GSTIN). Not repeated while the notice above already says it.
- **Day book** (F-24): the total row counts the vouchers. It shows the engine's total when the list
  holds one voucher type, as the product does ("Day Book > F4 (Voucher Type), and select the Debit
  Note voucher type. You can also see the Total amount from your debit notes.",
  <https://help.tallysolutions.com/day-book-tally/>, read 2026-12-05), and no amount over mixed
  types, which the help does not describe. Since round s30 F4 lists one type, and print and export
  leave the mixed total out too. The AI badge sentence under the table only shows in a
  release with the assistant.
- **Theme** (F-42, F-44): the theme control is a menu (Light, Dark, High contrast, Follow
  system) with the current one chosen, kept for the next start; popovers sit on `surface-3` and take
  the strong border in dark.
- **GST returns** (F-41) opens the month whose GSTR-1 is next due and names the date; the screen has
  no filing status to go by, so a return filed early still opens until its due date.
- **Home chart** (F-43): an axis with round figures and a text alternative naming each month's figure.
- **Setup** (F-32): Type starts empty; Continue asks for it.
- **DELIBERATE (product over review, F-31)** Backups keeps an explicit Save: "Press Ctrl+A to save the
  backup schedule" (<https://help.tallysolutions.com/local-backup/>, read 2026-12-05).
- **DELIBERATE (F-39)** a negative figure keeps the hyphen-minus: a figure copied or exported with a
  true minus sign is read as text by spreadsheets.

## Round s30: one save notice, cancel and delete

- **MATCHES** (F-08) every voucher type gives one notice when the worker has saved it, with the
  engine's number, party and amount. It offers Open (Page Up), not Undo: the product keeps no undo of
  a saved voucher; it lists Page Up for "the previously saved master or voucher", Alt+X to cancel and
  Alt+D to delete (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read
  2026-12-05). The notice stays 6 seconds and waits while the pointer is on it.
- **DELIBERATE** "sources silent" Alt+X and Alt+D work on the voucher's own screen and on any report's
  voucher row, after a question. The help says only "Press Alt+D, and press Enter to confirm", so the
  question's words are ours. What the engine refuses (a sale is never deleted, a settled bill) is
  said with its reason and offers no way to confirm.
- **DELIBERATE** the TDS, payroll and challan screens keep the note in their own page: they post from
  a working, not from a voucher form.

## Round s30: save, regions, company details

- **MATCHES** (F-10) Save is enabled by the engine's own check of the draft, and says its reason when
  it is not.
- **MATCHES** (F-23) a voucher's totals are the engine's, over the lines entered so far.
- **DELIBERATE (look, F-13)** Ctrl+Shift+F6 moves the keyboard between the content, the sidebar and
  the top bar; Tab stays inside the one it is in. The product has no such regions and its key list
  gives none (<https://help.tallysolutions.com/keyboard-shortcuts-tally-prime/>, read 2026-12-05). No
  control takes the keyboard by itself when a screen opens, except where its form says so.
- **MATCHES** (F-25) F11 and Alt+K open the open company's details, which can be altered. **DELIBERATE**
  "sources silent" on what a change may not do; ours refuses what would make a saved figure wrong:
  another financial year, another books date once there are vouchers or opening balances, another
  state, or another registration type for all periods, once vouchers carry GST (a change from a day
  is recorded on its own, below), and switching off a feature in use.
- **BUILT, PARTLY** (round s110; was NOT BUILT) changing between regular and
  composition from a day: each period's returns follow the type in force. **DELIBERATE** a change
  to composition is refused over a period whose GSTR-1 or GSTR-3B is marked filed, or a year whose
  annual return is recorded. **NOT BUILT**: a mark of a filed GSTR-3B cannot be taken back, so a
  wrong one blocks the change; CMP-08 filings are not recorded; the app opens the returns of
  today's type only, and an earlier CMP-08 is exported from the command line; a composition bill of
  supply is not printed; and an invoice whose supply and date lie on two sides of the change is
  refused for print and e-invoice. The product's own page for it found so far is of its earlier
  release
  (<https://help.tallysolutions.com/article/Tally.ERP9/Tax_India/gst_composition/gst_registration_change.htm>).

## Round s30: the rest of the UX review, walked in the release build

- **MATCHES** (F-01) a screen of another company is never drawn (`Shell::scope_to_company`).
- **MATCHES** (F-07) the palette and the "Discard?" question are over an open list of ledgers.
- **MATCHES** (F-14) every one-line field is 32 points tall in the input font (`ui::form::line`).
- **MATCHES** (F-22) a report has one name in its title, breadcrumb, key bar and palette row ("Trial
  balance", "Bills receivable"); every report's head ends with Print preview and Export. The sidebar
  keeps "Outstanding", which opens both bill reports.
- **MATCHES** (F-23) keys that arrive together act in the order they were pressed (`shell::burst`).
- **MATCHES** (F-23, s30) the Enter that answers "Save?" is taken by the voucher itself, not by the
  narration. An Enter that came in the frame before the narration took the keyboard back was lost
  (`u4_voucher_entry::the_second_enter_saves_when_it_comes_in_the_very_next_frame` failed before the
  fix). This is the likely cause of a quick second Enter lost on the first save of a session in the
  running app; the running app was not walked again after the fix. Only a bare Enter answers;
  Shift+Enter on the question goes back to the last amount and saves nothing
  (`u4_voucher_entry::shift_enter_on_the_save_question_goes_back_and_saves_nothing`, which failed
  at 9863edad, which brought the fault in, and passes on its parent).
- **MATCHES** (F-25) F3 opens the company switch also when there is no other company, and offers to
  create one (mock `start.switch-empty`).
- **MATCHES** (F-27) the open company is marked "Open now" in the company switch.
- **MATCHES** (F-37, F-45) an empty code is an em dash; the amount placeholder fits its box.
- **MATCHES** (F-29) a release without the assistant names none of the assistant's sources in the
  review queue or on Home.

## Round s30: several computers on one company

- **MATCHES** several users work on one company at once, each on the books as they were read; what one
  saves reaches the others in about two seconds
  (<https://help.tallysolutions.com/tally-prime-server/tally-prime-server-faq/>, read 2026-12-05).
- **MATCHES** two users see the same next voucher number; the first to save gets it, the other is told the
  new number and saves again
  (<https://help.tallysolutions.com/use-voucher-numbering-methods/>, read 2026-12-05).
- **DELIBERATE** "sources silent" on two users who change the same saved voucher: the second
  change is refused and the voucher is opened again, so neither undoes the other (round s110). Masters, company details, settings and payroll masters are checked the same way.
  A voucher begun before the figures it rests on changed is held once and then goes through.
- **DELIBERATE** (round s110) a computer that joins holds a whole copy of the books, and the access
  levels are applied by the program on that computer. Wrong passwords from another computer wait up
  to five minutes; on the main computer they never do. A secured company that needs an upgrade is
  upgraded at the first sign-in of a user who may change it.
- **DELIBERATE** the company file stays on one computer, which shares it (Several computers, from the
  palette or Company details) under an address and a code of 100 random bits; the product reads the files
  over a shared folder, which the file's write-ahead log does not allow. What passes is encrypted with a
  key made from the code (ChaCha20-Poly1305). Nothing is opened to the network before the user shares.
- **DELIBERATE** the other computers hold the books in memory, not in a file, and need the same version of
  Ledgerly. The books arrive before the sign-in, and nothing is shown until a user signs in.
- **DELIBERATE** users and passwords, encryption, backups and the live import are done on the computer that
  keeps the file. The product asks for exclusive access for restore and rewrite (the same FAQ).
- **DELIBERATE** when that computer does not answer, every screen says so, the books stay readable as they
  were, and nothing can be saved.
- **MATCHES** with security control on, a user signs in before anything of the company goes to another
  computer: the computer that keeps it answers nothing but the hello and the sign-in until then, and nothing
  again after a sign-out. The product's remote user enters an ID and password to log in for remote access
  (<https://help.tallysolutions.com/tally-prime/connected-services/remote-access-tally/>), and the company
  opens after the password is entered
  (<https://help.tallysolutions.com/docs/te9rel65/Banking/login_to_comp_with_tssid.htm>), both read
  2026-12-05. Open a shared company asks for the user name and password after the code (mock
  `lan.join-sign-in`, `lan.join-sign-in-wrong`). A computer that has not said hello, or whose hello was
  refused, is answered nothing.
- **MATCHES** when security control is switched on while another computer has the company open, that
  computer is given nothing more until a user signs in, and every screen says to close the company and
  open it again with a user name and password (mock `home.host-sign-in`); the books stay readable as
  they were.

## Round s30: performance on large companies (spec section 8)

Measured 2026-12-05 on the development machine (Linux, release build), with
`ledgerly-conformance/benches/company_file.rs` (`LEDGERLY_BENCH_VOUCHERS`) and
`ledgerly-app/benches/type_ahead.rs`. A web search on 2026-12-05 found help pages on troubleshooting
performance (<https://help.tallysolutions.com/checklist-for-troubleshooting-performance-issues-of-tallyprime/>,
<https://help.tallysolutions.com/tallyprime-server-guide-for-optimised-performance/>) that name what
slows loading (data size, users) but give no timings. A tallysolutions.com marketing article
("can your accounting software handle high transaction volumes") has a table of report times by
voucher count, with no test conditions; it is not used. So the targets are the spec's own.
The 100,000 column is one run without instrumentation at commit 3579a56b (open, the slowest save
but one of 20, the three reports, peak resident memory from `time -v`), on a machine that was not
otherwise idle; the 1,000,000 column is from earlier runs in this round with timing lines added,
and was not run again.

| Target (spec section 8) | 100,000 vouchers | 1,000,000 vouchers |
|---|---|---|
| Open, cold start < 1.5 s | 0.31 s | **4.4 s, NOT MET** |
| Voucher save p95 < 30 ms | 10 ms (104 ms before this round) | **99 ms, NOT MET** |
| Trial balance, BS, P&L < 300 ms | 2 to 8 ms | 104 to 149 ms |
| Type-ahead over 50k ledgers < 16 ms | 7.5 ms, slowest keystroke of 37 | (does not depend on vouchers) |
| Memory < 500 MB | 240 MB | **2.3 GB peak, NOT MET** |
| Books handed to the screens (our own 16 ms frame) | **39 ms, NOT MET** | **457 ms, NOT MET** |

- **BUILT** a save no longer copies every voucher to check physical counts unless the change has
  stock lines, before or after; numbering goes over the books once, not three times.
- **MET in round s31** (open, save and the hand-off; memory is in the round s32 section) at
  1,000,000 vouchers. As written in round s30: the books are held whole in memory and every save still makes
  one pass over the vouchers (numbering) and applies the change to the whole set; opening reads
  every voucher. Meeting the targets needs indexes kept beside the books (next number per type,
  series and period; bills per ledger) and screens that read the books without a copy. Each index
  must change at every place a voucher changes (commands, the store's follow and replay, the live
  import), so a missed place would show a wrong number; it was not started in this round.
- The 2.3 GB peak includes building and writing the synthetic company in the same process, so the
  app's own footprint is lower; it was not measured apart.

## Round s31: performance on large companies, measured again

Measured 2026-12-05 at commit e0ff63e6, release build of
`ledgerly-conformance/benches/company_file.rs`, one clean run per column with no timing lines. Each
company file was written by an earlier run (`LEDGERLY_BENCH_FILE`), so the run that measured only
copies it and opens the copy; the peak memory from `time -v` is the measuring process alone. The
machine was shared (load average 14 to 19 during the 1,000,000 run), so the figures vary by about a
fifth from run to run; earlier runs in this round gave open 1.16 to 1.29 s and save 6 to 10 ms at
1,000,000. Type-ahead was not run again: nothing it reads changed.

| Target (spec section 8) | 100,000 vouchers | 1,000,000 vouchers |
|---|---|---|
| Open, cold start < 1.5 s | 0.10 s | 1.19 s (4.4 s in s30) |
| Voucher save p95 < 30 ms (slowest but one of 20) | 5.7 ms | 8.4 ms (99 ms in s30) |
| Save while a screen holds the books < 30 ms | 5.7 ms | 7.6 ms |
| Trial balance, BS, P&L < 300 ms | 2.4 to 5.3 ms | 53 to 83 ms |
| Memory < 500 MB | 136 MB | **991 MB peak, NOT MET** (2.3 GB in s30) |
| Books handed to the screens (our own 16 ms frame) | 0.02 ms (39 ms in s30) | 0.34 ms (457 ms in s30) |

- **BUILT** the books keep their vouchers, postings and stock movements in shared parts
  (`ledgerly-model` `shared_rows`): handing them to a screen copies no voucher, and a save made while
  a screen holds them copies only the parts it changes.
- **BUILT** the next number per type, series and period is read from an index kept beside the books
  (`ledgerly-engine` `NumberIndex`), changed at every save by the Api and rebuilt at every load. Where
  it cannot be trusted (a voucher numbered in an older format, a number too long to read, a changed
  year) the books are read as before. A debug build compares it with one built from a full replay
  after every save, and a property test compares the indexed and reading engine paths.
- **BUILT** opening decodes the log on several threads and applies it in log order on one; the
  postings are worked out on several threads and sorted as one pass would.
- **MEASURED AGAIN in round s32** (see that section) memory at 1,000,000 vouchers: every voucher, posting and stock movement is held in
  memory as decoded values (about 1 KB a voucher). Meeting 500 MB needs a smaller form for the
  vouchers held (for example, ledgers and narrations interned) or vouchers read from the file on
  demand; neither was started in this round.
- Bills per ledger are still worked out from the postings on each report; the reports are within
  their target at 1,000,000, so no index was added for them.

## Round s31: what reads the whole log

Before this round several screens read every record of the log each time they were drawn. Each
now reads only what it shows, and is compared with the whole-log read in tests
(`ledgerly-api` `records_about` tests, `ledgerly-store` `s31_trail`). The Api checks the trail
against one read from the whole log after every save in a debug build, as it does the books.

- **BUILT** the voucher view's audit card and the day book's Entered by and Origin columns read the
  journal (kept in memory) and the records about their own vouchers, which a trail kept beside the
  books finds (`ledgerly-store` `trail`: the records of each voucher, read at open and kept current
  at every save). At 1,000,000 vouchers (release, `company_file` bench, 2026-12-05) the voucher
  view takes 0.1 to 0.4 ms and the day book of one day (2,740 rows) 44 to 116 ms.
- **BUILT** the upgrade on open reads only the newest record (which build wrote the file last).
- **BUILT** the cheque register, the budget reports and the bank statements read the journal,
  which holds every record they look at (settings and stored statements); the budget and cheque
  range setters already read it.
- **BUILT** a refusal that names a deleted ledger reads the name from the trail.
- **DELIBERATE** the audit reports (object history, edit log, deleted and altered, back-dated, edits
  after the lock) and the integrity certificate still read the whole log: what they report is the
  whole log, and the certificate is the check of every record's hash. They run only when asked for.
- A copy whose books could not be read again after a save (stale) reads the whole log for these
  screens until its next load, as before.

## Round s31: the release walk (F-13, F-18, F-23, F-32)

The app was walked by hand on 5 Dec 2026: a `--release` build in Xephyr (1280 x 800, no session
bus, fresh home folder), with keys sent through XTEST. The shots are not kept in git.

- **MATCHES** (F-32) on a new company, Type starts empty ("Choose..."). Tab passes through it
  without picking anything. With a name typed, the line by Continue says "Choose the state the
  company is in."; once the state is chosen it says "Choose the type of business."
- **MATCHES** (F-13) from Home, Tab reaches New sale. Each press of Ctrl+Shift+F6 then moves the
  keyboard to the next region, in this order: sidebar (Home) → top bar (company chip) → content
  (back on New sale). Tab stays inside the region it is in: Home → Review queue in the sidebar,
  company chip → date chip in the top bar.
- **MATCHES** (F-23) the first save of the session: sample company, sales invoice to Kisan Seva
  Kendra, one line. After the narration, two Enters 30 ms apart saved SI/0418 (the notice reads
  "Saved Sales SI/0418 · Kisan Seva Kendra · ₹9,086.00") and opened SI/0419. Neither Enter was
  lost.
- **MATCHES** (F-18) at 800 x 520 the sidebar is the icon rail and the page-head actions wrap
  under the title. The invoice sheet is cut at the right edge, as in the mock's
  `small.sales-invoice.default`.
- **FIXED** a long name in a type-ahead list was drawn over the line to its right ("Lakshmi Farm
  Supplies" over "Sundry Debtors · 33ZZZZZ0007Z1ZQ"). Now the name is cut with "…" and shown whole
  on hover (`voucher_sheet::type_ahead_tests`, failed before the fix).
- **FIXED** an unknown item read "...or create it in Masters.." under the totals, with two full
  stops (`item_invoice::draw::tax_note_tests`, failed before the fix).
- **FIXED** a party with no balance yet read "balance not shown (the trial balance has no row for
  ledger 21, so no balance is shown)". That exposed an internal number and appeared for every new
  party. The engine now says the balance is nil itself:
  `ledgerly_reports::trial_balance::ledger_closing` runs the same computation and checks as the
  trial balance and gives `LedgerClosing::Nil` for a zero closing balance. Only a ledger that is
  not in the books is `Unsupported`.
  The screens write it "nil" in a sentence ("balance now nil, after saving ₹9,086.00 Dr") and "Nil"
  in a foot box. "Nil" is TallyPrime's own word for a zero balance ("Setting the Opening Balances
  of Ledgers to Nil",
  <https://help.tallysolutions.com/docs/te9rel66/Reports/Display_Registers_Ledgers/Set_Opbalances_to_Zero.htm>,
  read 2026-12-05). Tests, each seen failing first:
  - `s9_invoice_bills::a_party_with_no_balance_yet_is_nil_now`, which replaces
    `a_ledger_without_a_balance_row_gives_unsupported`, the test that pinned the old behaviour;
  - `s9_invoice_bills::a_ledger_not_in_the_books_gives_unsupported`;
  - `item_invoice::draw::tax_note_tests::a_nil_balance_reads_nil_and_names_no_ledger_number`;
  - `voucher_entry::display::tests::a_nil_balance_is_written_nil_and_is_not_overdrawn`.
- **FIXED** other messages that named an existing ledger or voucher by its internal number now use
  its name or voucher number:
  - "ledger 6 is not a bank account" (cheque ranges and cheque layouts) now reads "Vardhaman
    Logistics is not a bank account" (`s25_cli_cheques`, failed first);
  - the GSTR-1 JSON refusal ("voucher 12: ...");
  - "print voucher 12" and "cheque of voucher 12";
  - "e-invoice of voucher 12".
  The messages for an id that matches nothing in the books keep the id: there is no name to give.
- **FIXED** after Enter picked a state, the field still showed the typed text ("Mahara") and both
  it and the next field were outlined, until the next repaint. Cause: `ui::pick` took the Enter
  before drawing the field, but applied the choice and moved the keyboard on only after drawing
  it. A keyboard choice is now applied before the field is drawn; a click choice, which is only
  known after drawing, asks for the next frame at once.
  `ui::pick::tests::the_frame_that_picks_with_enter_draws_the_choice_not_the_typed_text`
  reproduced it in-process and failed before the fix.

## Round s31: the 20 worst pairs in COMPARE

These are the 20 lowest-SSIM pairs at the start of the round, all in the high-contrast theme.

- `import.file-error`, `import.file-overwritten`, `import.file-transactions`,
  `import.file-imported`, `import.file-masters`, `import.file-missing-choice`,
  `import.file-backed-up`, and their `hi.*` versions (12 pairs): same content, different scroll.
  The mock's capture starts at the XML card's head. The app keeps its breadcrumb pinned and
  scrolls the card to the part that changed (the result line). **DELIBERATE**: the result has to
  be in view after an import.
- `small.sales-invoice.default`: scroll offset only. The mock is scrolled to the lines, the app
  opens at the head. Both cut the sheet at the right edge.
- `sales-invoice.save-confirm`: **FIXED** the key bar now reads "Confirm save · Enter Yes · Esc No"
  (mock index.html:2148; `u5_item_invoice::the_key_bar_asks_confirm_save_with_yes_and_no`, failed
  first). **DELIBERATE**: the amount in words is the engine's `amount_in_words` ("Rupees Two Lakh
  ... Only", card C1), not the mock's lower-case text. The rest is scroll offset.
- `audit.default`: **FIXED** in round s31 (ff64e15c), the tabs ran over the subtitle. What is
  left: the columns are cut with "…" where the mock wraps (F-17), and the default period is the
  last voucher date (see above).
- `bank.ai-suggestions`: fixture data. The capture company has one suggestion from the engine; the
  mock shows five made-up rows.
- `payroll.pay-head-list`: the sidebar lists only the features the capture company has on
  (round s30, F-26). That company has no lock, so no "Locked to" chip. The table rows are the same.
- `profit-and-loss.provisional`: the mock's "Net profit ... checked by the engine" line is not
  drawn (DELIBERATE, see the profit and loss section). The engine's notes sit under the statement.
- **FIXED** found in the s31 recapture: `tds.statement-refused` had joined the worst 20 (SSIM 0.47).
  Since ff64e15c the TDS screen scrolled to the statement card on every open, which hid the
  deductions table behind the refusal. It now scrolls only when the card's title and first field
  are out of view (`tds::draw::reveal_tests`, failed first, by compile error), so the deductions
  stay in view (0.54) and the Form 27Q card still shows its form.

## Round s32: memory at 1,000,000 vouchers

Measured 2026-12-06 on the development machine (Linux, release build of
`ledgerly-conformance/benches/company_file.rs`, one clean run per column; load average 12). The
company files were written by an earlier run (`LEDGERLY_BENCH_FILE`), so the measuring process only
copies and opens one; the bench now prints the resident memory before open, after open and at the
end (`/proc/self/status`), and the peak is `time -v`'s maximum resident set, as in round s31.

| Target (spec section 8) | 100,000 vouchers | 1,000,000 vouchers |
|---|---|---|
| Open, cold start < 1.5 s | 0.12 s | 1.25 s |
| Voucher save p95 < 30 ms (slowest but one of 20) | 7.4 ms | 7.5 ms |
| Save while a screen holds the books < 30 ms | 5.8 ms | 10.1 ms |
| Trial balance, BS, P&L < 300 ms | 2.6 to 5.4 ms | 58 to 73 ms |
| Memory < 500 MB, peak | 110 MB (113 MB before the lists) | **710 MB, NOT MET** (815 MB before the lists, 1,003 MB at the start of the round, 991 MB in s31) |
| Memory after open | 108 MB | 664 MB (770 MB before the lists, 958 MB at the start of the round) |
| Books handed to the screens (our own 16 ms frame) | 0.01 ms | 0.30 ms |

- The peak is within 50 MB of the memory held after open, so what is held, not the work of
  opening, decides it. Running the start-of-round build with `MALLOC_ARENA_MAX=1` gave 896 MB after
  open and with `MALLOC_TRIM_THRESHOLD_=0` 885 MB: the allocator's own share is about 70 MB.
- **BUILT** a voucher's GST record and its identity from the other program, and a line's bank
  details, are held behind a pointer (`Option<Box<_>>`), so a voucher without them pays one pointer
  each: a voucher takes 312 bytes in line (392 before) and a ledger line 88 (144). The stored form
  is unchanged (serde writes a boxed value as the value), so every file opens as before and the
  books are still compared with a full replay after every save in a debug build.
  `ledgerly-model/tests/s32_voucher_size.rs` holds the bounds, worked out from the types.
- **BUILT** a line's bill and cost allocations, and a voucher's inventory lines, additional costs
  and foreign-currency amounts, are a list that takes one pointer in its owner and holds no memory
  while it is empty (`ledgerly-model/src/thin_vec.rs`); a `Vec` took three words even when empty.
  The stored form is unchanged: the list is written as a sequence of its items, as a `Vec` was,
  and `ledgerly-store/tests/s32_voucher_stored_form.rs` checks the SHA-256 of a voucher's stored
  bytes against the value observed at 2338059a, with and without every list filled. Measured again
  the same day with this change (two runs; load average 10): 1,000,000 vouchers peak 707 and
  710 MB, 662 and 664 MB after open; open 1.40 s on the quiet run (1.90 s on a busy one); save
  7.0 ms; reports 63 to 74 ms. `s32_voucher_size.rs` holds the new bounds, derived from the types.
- **MET (round s66)** memory at 1,000,000 vouchers: peak 477 to 478 MB (10^6 bytes; 455 to 456 MiB) against 500 MB (10^6 bytes, coordinator ruling 2026-12-09) in five of five runs (see the round s66 entry below); 502 to 509 MB (10^6 bytes; 479 to 486 MiB) after round s65. Before round s65 it was 727 MB (10^6 bytes; 693 MiB), and 835 MB (10^6 bytes) before the lists above; earlier rounds wrote these as 710 and 815 MB, reading `time -v`'s kilobytes (1,024 bytes) as thousands of bytes, and every earlier peak resident figure in this file was read the same way (multiply by 1.024 for 10^6 bytes). What a two-line voucher of the
  bench held before the lists above (each now about two words less per list): the voucher itself (320 bytes with its key), its two lines (about
  190 bytes with the allocator's header), its number (32), two postings (96) and its share of the
  number index and the trail (about 60 bytes). Reaching 500 MB needs about 200 bytes less per
  voucher, which only a smaller form for the vouchers held (lines, numbers and the rarely used
  fields packed together) or vouchers read from the file on demand can give. Either changes how
  some 270 places outside the tests read the vouchers; it was not started in this round.
  Measured again in round s53 (2026-12-08, release `company_file` bench at 1,000,000 vouchers,
  the company file written by a first run, then two clean runs with nothing else building):
  peak 710 and 706 MB, 664 and 660 MB after open, open 1.26 s and 1.48 s. Unchanged since round
  s32; still NOT MET. The smaller voucher form was not started: it changes how the vouchers are
  read in some 270 places, and a slip there is a wrong figure.
- **BUILT (round s60)** opening a large company no longer holds its postings and voucher numbers
  twice. Measured with a counting allocator in a local copy of the bench (never committed), the
  end of opening held 104 MB more than the books keep: the postings three times over (each
  thread's run, the joined list with its sort buffer, and the parts cut from it) and the number
  index's per-thread reads beside a merged copy. The postings are now taken day by day in id
  order straight into their parts (`ledgerly-store/tests/s60_postings_order.rs` checks the order
  and the voucher named on a negative line against the rules worked out in the test), the number
  index merges each thread's sorted reads as it goes, and rows cut from a list give its room
  back as they are cut. A voucher's series, external reference and price level are held as a
  boxed `str` (two words) instead of a `String` (three): a voucher takes 240 bytes in line (264
  before; `ledgerly-model/tests/s60_voucher_size.rs`). The stored form is unchanged.
  Every figure is the same: the bench's trial balance, balance sheet, profit and loss, day book,
  postings, vouchers and the 21 saved vouchers were digested before and after and match.
  Measured 2026-12-08 (release `company_file` bench at 1,000,000 vouchers, the company file
  written by a first run, clean builds of acd719f5 and of eba02a32, each run alone; the load
  average was 6 to 9 from other users' processes throughout, which moves the times, not the
  memory): before, peak 710 and 706 MB, 665 and 661 MB after open, open 1.15 s and 1.13 s;
  after, peak 616, 628, 618 and 626 MB, 578 to 590 MB after open, open 1.05 s to 1.54 s (1.05 s
  twice on the quietest pair). Still NOT MET (about 620 MB against 500 MB). What is left,
  from the live heap after open (515 MB): the vouchers themselves 248 MB, their ledger lines
  112 MB (128 MB with the allocator's headers), the postings 96 MB, the number index 32 MB, the
  trail 16 MB and the numbers' text 10 MB (32 MB in the allocator); the allocator keeps about
  70 MB more resident than is live (`MALLOC_TRIM_THRESHOLD_=0` gave 586 MB after open before
  this round's work, but setting it from the program needs `unsafe` or another allocator, a new
  dependency). The rest needs the voucher number and the ledger lines held in a smaller form,
  which changes how some 350 places read them; not started.
- **BUILT (round s63)** a voucher's narration is held as a boxed `str` (two words) instead of a
  `String` (three): a voucher takes 232 bytes in line (240 before;
  `ledgerly-model/tests/s63_voucher_size.rs`). The stored form is unchanged. Every figure is the
  same: the bench's trial balance, balance sheet, profit and loss and all 1,000,021 vouchers
  (the 21 saved by the run included) were digested before and after and match. Measured
  2026-12-08 (release `company_file` bench at 1,000,000 vouchers, the company file written by a
  first run, then two runs of each build one after the other; other builds and other users'
  processes ran throughout, so the times say little and the peaks move by about 15 MB between
  runs of the same build): before, peak 642 and 656 MB, 604 and 618 MB after open; after, peak
  626 and 616 MB, 588 and 578 MB after open. Still NOT MET.
- **BUILT (round s64)** a voucher's unknown imported fields (rule A9) are held behind one
  pointer, null while there are none, instead of a map held in line (three words): a voucher
  takes 216 bytes in line (232 before; `ledgerly-model/tests/s64_voucher_size.rs`). The stored
  form is unchanged, `{}` when there are none (`ledgerly-store/tests/s64_voucher_extra_stored_form.rs`).
  Every figure is the same: the bench's trial balance, balance sheet, profit and loss, day book,
  postings and vouchers at open and at the end, and every save, were digested before and after
  and match (31 digests). Measured 2026-12-08 (release `company_file` bench at 1,000,000
  vouchers with a counting allocator in a local copy of the bench, never committed; two runs of
  each build; load average 12 to 13 from other users' processes): the live heap after open went
  from 507 MB to 491 MB in both runs; the peak resident set moved within its noise (614 and 617
  MB before, 603 and 618 MB after). Still NOT MET.
- **BUILT (round s64)** a voucher's number is held as a boxed `str` (two words) instead of a
  `String` (three): a voucher takes 208 bytes in line (216 before;
  `ledgerly-model/tests/s64_voucher_size.rs`). The stored form is unchanged. The same 31 digests
  match before and after. Measured 2026-12-08 as above (two runs, load average 9): the live heap
  after open went from 491 MB to 483 MB in both runs; peak resident set 590 and 591 MB. Still
  NOT MET (about 590 MB against 500 MB). What the live heap after open holds now (483 MB): the
  vouchers in their lists 216 MB (208 bytes and the id each), their ledger lines 112 MB (one
  block of two 56-byte lines per voucher, 128 MB with the allocator's headers), the postings
  96 MB (48 bytes each), the numbers' text 9 MB (32 MB in the allocator, which takes 32 bytes for
  each short text), and the number index and the trail. Each further word taken off a voucher
  saves 8 MB; a ledger line of 48 bytes would save 16 MB (the one-byte input-credit choice
  after the amount pads the line to 56); the rest needs the lines held in the voucher's own
  block or the rarely used fields packed together, which changes how some 350 places read them.
- **BUILT (round s65)** a voucher's rarely used fields (series, supply and payment dates, unknown
  imported fields, price level, additional costs and foreign currency amounts) are held together
  behind one pointer, null while all are empty (`Voucher::rare`), and its accounting lines as a
  boxed slice (two words) instead of a `Vec` (three): a voucher takes 144 bytes in line (208
  before; `ledgerly-model/tests/s65_voucher_size.rs`). The stored form and the debug form are
  unchanged: each field is still written, read and printed under its own name in its old place
  (`ledgerly-store/tests/s65_voucher_rare_stored_form.rs` holds the record hashes and the debug
  form observed on the tree before the change). The reference number and date, the GST, the place
  of supply and the Tally identity stay where they were: they are on every purchase, GST invoice
  or imported voucher, and packing them would make real books bigger. A voucher with any of the
  seven rare fields set holds the whole set (64 bytes, 80 in the allocator) where it held 64 bytes
  in line, so an imported voucher with unknown fields or one in a foreign currency is about 24
  bytes larger than before and every other voucher 64 bytes smaller. The number index, built on
  several threads when the books open, held one 48-byte entry per numbered voucher and a list of
  every voucher while it counted; each thread now keeps only the counters (8 bytes each) and walks
  its own share of the books, and the index built is the same (`s31_number_index.rs`). Every
  figure is the same: the bench's trial balance, balance sheet, profit and loss, day book, postings
  and vouchers at open and at the end, and every save, were digested at each step and match the
  baseline (31 digests). Measured 2026-12-08 and 2026-12-09 (release `company_file` bench at
  1,000,000 vouchers on a new company file written by a first run of the baseline build, with a
  counting allocator in a local copy of the bench, never committed; two runs of each build, load
  average 5 to 20 from other users' processes):

  All figures in this table are in 10^6 bytes; the peak resident set is `time -v`'s maximum in
  kilobytes of 1,024 bytes, shown in 10^6 bytes with MiB after it.

  | Build | Live heap after open | Peak live heap | Peak resident set |
  |---|---|---|---|
  | c2323fd4 (before) | 483 MB | 542 MB | 603 and 601 MB (575 and 573 MiB) |
  | rare fields behind one pointer | 427 MB | 486 MB | 547 and 549 MB (522 and 524 MiB) |
  | lines as a boxed slice | 419 MB | 478 MB | 543 and 536 MB (518 and 512 MiB) |
  | number index from counters | 419 MB | 443 MB | 528 and 528 MB (504 and 503 MiB) |
  | number index without a voucher list | 419 MB | 435 MB | 519 and 521 MB (495 and 496 MiB) |
  | a ledger line of 48 bytes (below) | 403 MB | 419 MB | 502, 509, 506 and 504 MB (479, 486, 483 and 481 MiB) |

  A ledger line's bank details and invoice-level input-credit choice are held together behind one
  pointer, null while both are empty (`LedgerLine::rare`): the one-byte choice padded every line
  from 48 bytes to 56, and a line now takes 48 (`s65_voucher_size.rs`). A bank line holds its
  details inside that block (72 bytes requested where the details alone were 64; both are an
  80-byte block in the allocator), so it takes no more room; no screen sets the choice, so only
  an imported line that carries it pays for a block it did not have. The stored and debug forms
  are unchanged (`ledgerly-store/tests/s65_line_rare_stored_form.rs`, observed on the tree before).
  Replaying a cancellation no longer makes an empty block for a cancelled voucher.

  **Still NOT MET:** the peak resident set is 502 to 509 MB (10^6 bytes; 479 to 486 MiB) in four
  of four runs, 2 to 9 MB over the target, with a spread of 7 MB between runs (`time -v`: 490,192
  to 497,128 kB of 1,024 bytes). The spec (section 8, "Memory < 500 MB") is read in 10^6 bytes
  (coordinator ruling 2026-12-09). Open took 1.07
  s to 1.25 s throughout. The peak is now the memory held after open (476 to 483 MB resident)
  and at the end (484 to 491 MB). What the live heap after open holds (403 MB): the vouchers in
  their lists 152 MB (144 bytes and the id each), their ledger lines 96 MB (one block of two
  48-byte lines per voucher, 112 MB in the allocator), the postings 96 MB (48 bytes each), the
  number index 30 MB, the trail 16 MB and the numbers' text 9 MB (32 MB in the allocator, which
  takes 32 bytes for each short text). Not built, should more room be wanted: the voucher id is
  held twice, as the map's key and in the voucher (8 MB), and each short number text takes a
  32-byte block for about 10 bytes.
- **BUILT (round s66)** opening holds less memory beside the books. The log is read in pages of
  500 records instead of 2,000: a decoded page is one block, given back once the page is applied,
  among the blocks of the vouchers decoded on the same thread, so a large page left large gaps
  that the program kept after opening (about 3.5 MB on each of eight decoding threads, by glibc's
  `malloc_stats` in a local copy of the bench). And the number index keeps the numbers in 16 sets
  by the top bits of their hash, made one at a time from the threads' sorted runs, each run giving
  up its share as soon as a set is made; one set of every number held a list of all of them (and a
  sorting buffer) beside the set it built, about 14 MB above the index at the end of opening. The
  index is the same (`s31_number_index.rs` compares it with one kept voucher by voucher), and every
  figure is the same: the 31 digests of the bench match the baseline. Measured 2026-12-09 (release
  `company_file` bench at 1,000,000 vouchers, counting allocator in a local copy of the bench,
  never committed; load average 5 to 9 from other users' processes). All figures are in 10^6
  bytes; the peak resident set is `time -v`'s maximum in kilobytes of 1,024 bytes, and the
  bench's own peak (the kernel's high-water mark, read at the end) is shown after it:

  | Build | Live heap after open | Peak live heap | Resident after open | Peak resident set | Open |
  |---|---|---|---|---|---|
  | 0a89b351 (before) | 403 MB | 419 MB | 490 MB | 505 and 503 MB | 1.06 to 1.11 s |
  | pages of 500 records | 403 MB | 419 MB | 470 MB | 485 MB in two runs | 1.02 to 1.05 s |
  | and the numbers in 16 sets | 403 MB | 406 MB | 471 MB | 476.5 to 477.0 MB in five runs (bench: 477.7 to 478.3 MB) | 1.01 to 1.17 s |

  Pages of 200, 100 and 50 records held 484, 478 and 474 MB at their peak but opened in up to
  1.37 s; fewer glibc arenas (`MALLOC_ARENA_MAX`, an environment setting, tried only to find the
  cause) held 491 to 512 MB with 2 to 8 arenas and opened in up to 2.0 s. Joining per-thread sets with
  `BTreeSet::append` removed the peak too but left the set's nodes less full (11 MB more after
  open), so it was not kept.

## Round s51: alteration captures against the mock

The alteration states captured in round s51 (`payment.alter-double-entry`, `order.alter`,
`stock-note.alter`, `stock-journal.alter`, `physical-stock.alter`, three themes) were looked at
beside the mock. What differs:

- **FIXED (round s51)** the voucher and invoice screens drew an alteration's number twice
  ("Payment alteration PY/0305 PY/0305"): the title holds it and the heading added the stored
  number again. The heading now draws none when altering, as the stock screens already did
  (`ledgerly-app/tests/s51_alter_heading.rs`).
- **FIXED (round s52)** the mock draws an alteration's number as a lighter span after the title
  ("Payment alteration" bold, "PY/0305" lighter); the app drew it bold inside the title on every
  alteration screen. The head is now "{type} alteration" and the number in the lighter span on the
  voucher, invoice, stock journal, note, physical stock and payroll alterations; the breadcrumb and
  key bar keep the whole name, as the mock's do (`ledgerly-app/tests/s52_alter_number_span.rs`).
- **FIXED (round s52, mock)** the double entry table of `payment.alter-double-entry` has a Group
  column in the app (Purchase Accounts, Direct Expenses, ...); the mock's table had none. Every other
  double entry table of the mock (journal, contra, the journal's TDS states) and its single entry
  payment table have the column, so the mock's `payDoubleAlter` (also `payment.double-entry`) now
  draws it, each ledger's group from the mock's ledger data. This makes the mock consistent with
  itself; it is not a reading of the product's pages.
- **FIXED (round s52, mock)** the stock journal is numbered "1" in the app (the sample's Stock
  Journal type has no prefix) and was `SJ/0001` in the mock's stock-journal states; the app titles it
  "Stock Journal" where the mock wrote "Stock journal". The sample decides: its `SERIES`
  (`ledgerly-sample/src/load.rs`) prefixes only the accounting types, and the mock's notes, orders
  and physical stock already used the bare counter and the type's name. The mock's new stock journal,
  `stock-journal.alter` and the numbering states now read "Stock Journal 1" (`Prefilled 1`).
  SJ/0002 to SJ/0004 of `stock-journal.alter-godowns`, `-alloc-rate`, `-mfg` and `-mfg-additional`
  are set when those states get their app fixtures.
- **FIXED (round s52)** a stock journal line opened for alteration showed its rate as typed
  ("5400") where the mock shows 5,400.00. The stock journal's and the note's rate boxes (and an
  allocation's own rate) now show the rate grouped with two decimals unless the keyboard is on them,
  as the invoice's already did; the draft keeps the plain text the parser reads
  (`ledgerly-app/tests/s52_alter_rate_shown.rs`).
- **FIXED (round s52, capture)** the delivery note in the orders fixture is against SO/0001, so the
  app's alteration showed Order No(s), the Pre-Close Qty and Reason columns and Tracking No. "Not
  Applicable"; the mock's `stock-note.alter` is a note with its own tracking number. The mock's state
  names the bills pending sample (its `STOCK_NOTE.alter` comment), which is the notes fixture
  (`GodavariNotes`, DlvN/0001 with tracking DlvN/0001), so the capture now runs on that fixture
  instead of changing the mock.
- The mock's `order.alter` date was 21 Nov while its heading said 18-11-2026 and the fixture's
  SO/0001 is dated 18 Nov; the mock now says 18 Nov (round s51).
- Round s52 captures (three themes): every alteration state again (the number span), the stock journal
  and note states (the grouped rate), and four alteration states that had none:
  `day-book.altered-invoice` (SI/0412's nozzles typed from 67 to 60 and saved: 1,49,329.00, by hand
  (25 x 3,850.00 + 60 x 505.00) x 1.18 = 1,26,550.00 x 1.18 = 1,49,329.00, the notice "Altered Sales
  SI/0412"), `sales-invoice.alter-cash` (SI/0415 received in Cash) and `payroll.voucher-alter`
  (journal 7), and `journal.alter-tds` (the bill of `journal.tds` saved, reopened and typed down to
  10,000.00: the card shows 1,20,000.00 to date and tax 200.00, the mock's figures), and
  `contra.alter-forex` (the forex sample's contra of 12 Nov, typed again as $500 @ 83: Transfer
  41,500.00, the mock's figure). Still without app captures, each needing a fixture: `payment.alter-cost-categories`, `sales-invoice.alter-forex` and
  `stock-journal.alter-godowns`, `-alloc-rate`, `-mfg`, `-mfg-additional`.
- Round s53 captures (three themes) of those six, each on a fixture of its own in `ui_snapshots`:
  `sales-invoice.alter-forex` (the export invoice of `sales-invoice.forex-bills` saved as SI/0419,
  typed down to 8 valves: 6,560.00 and bills $50 and $30 @ 82, the mock's figures);
  `payment.alter-cost-categories` (PY/0319 of 20 Nov on Pune 4,000, Nashik 2,500 and Ozar pump
  house 6,500, Pune typed to 4,500 and Nashik to 2,000); `stock-journal.alter-godowns` (Store
  Room 2 at 3,120.00 = 6,240.00, total 10,940.00), `-alloc-rate` (its own rate 3,000.00: 6,000.00,
  total 10,700.00), `-mfg` (the lateral typed to 3,200: 15,960.00) and `-mfg-additional` (wages
  950), each the mock's figure. The mock's stock journal alteration states are numbered as the app
  numbers a stock journal (2, 3, 4), not SJ/0002 to SJ/0004. Remaining differences recorded below.
- **FIXED (round s52)** found in the `contra.alter-forex` capture: the contra's foot box drew its
  total row's amount over a long label ("Saptagiri Commercial Bank A/c after"). An amount with no
  room beside its label now goes on the line under it (`ledgerly-app/tests/s52_foot_box_long_label.rs`).
- **FIXED (round s53, mock)** the same foot box: the mock's forex contra states (`contra.forex`,
  `contra.alter-forex`) showed only the Transfer row, while the app adds the credited account's
  balance after it, as the mock's `contra.default` does for Cash. The mock's forex states now have
  the row: the product shows a ledger's balance while a voucher is entered ("Show Current Balance of
  Ledgers", help.tallysolutions.com/f12-configurations-in-txns/, read 2026-12-07; the page offers
  "Show Balances as on Voucher date" as well, and names no default). The balance after saving is
  ours, worked out on the voucher's date as every balance line of the entry screens is. The mock's
  long total label puts its amount on the line under it, as the app does (`.taxrow.wrap`).
  `contra.forex` is numbered CT/0023 in the mock, the forex sample's next contra (CT/0022 is the
  sample's own, 12 Nov). Hand checks in the mock: 7,27,524.50 - 41,000.00 - 41,000.00 = 6,45,524.50
  on 21 Nov; 6,50,140.00 - 41,500.00 = 6,08,640.00 for the alteration.
- **FIXED (round s53)** found while settling the line above: a payment, receipt or contra open for
  alteration showed its account's balance after saving with the stored voucher counted as well as
  the typed one (`contra.alter-forex`: Saptagiri after 5,67,640.00 = 6,50,140.00 - 41,000.00 -
  41,500.00). `Api::balance_change_without` puts the draft in the stored voucher's place, as saving
  an alteration does (help.tallysolutions.com/edit-log-for-masters-transactions/, read 2026-12-06),
  and the entry screen asks it for an alteration: 6,08,640.00, the trial balance's once the
  alteration is saved (`ledgerly-sample/tests/s53_alter_balance.rs`, a full replay among them;
  `ledgerly-app/tests/s53_alter_balance_after.rs`).
- **FIXED (round s54)** with that answer, the reason for the round s33 DELIBERATE line (an invoice
  open for alteration shows no "balance now, after saving" line, because the engine counted the
  stored invoice twice) is gone for the balance. The mock's `sales-invoice.alter` showed the line
  with the stored invoice counted twice (1,93,500.00 now, 3,47,000.00 after); it now takes the
  stored voucher's own amount off before adding the typed one, on the voucher's date (1,93,500.00
  after, unchanged). The invoice screen asks `balance_change_without` for an alteration: SI/0412
  untouched reads 1,93,500.00 Dr now and after; typed down to 60 nozzle sets, 1,89,329.00 Dr after
  (`ledgerly-app/tests/s54_invoice_alter_balance.rs`, derived by hand from the sample).
- **FIXED (round s56)** a refused invoice alteration drew the balance line all the same: the
  sample's SI/0372, refused because its stored tax is not what the engine works out for the same
  lines, read "balance now 1,20,000.00 Dr, after saving 1,41,600.00 Dr" for an invoice that cannot
  be saved. It was also the cause of a flaky test: under load the line came before the refusal and
  `every_untouched_sales_alteration_shows_the_same_balance_after_saving_as_now` read it (failed
  once in the gates on 67f0ea7d). An alteration now asks for and shows the line only once the
  opened draft was checked to give the stored invoice back (`ItemInvoiceScreen::balance_checked`;
  test `a_refused_alteration_shows_no_balance_after_saving`, seen failing:
  `s56-seen-failing/app-refused-alteration-balance.txt`).
- **FIXED (round s55, app and mock)** a cash sale's balance line: the mock wrote "Cash sale: amount goes to Cash."
  and the app gave the buyer ledger's line ("Cash sale (unregistered): balance now nil, after saving nil (engine).",
  `sales-invoice.alter-cash`). The product shows "the account balance of the party ledger just below the Party A/c
  name field" (help.tallysolutions.com/f12-configurations-in-txns/, read 2026-12-08), and the Party A/c name of a
  cash sale is Cash or a bank ("Select Cash or Bank for cash sales", help.tallysolutions.com/sales-of-goods-services/,
  read 2026-12-08); here that is the Received in ledger, the buyer box being Party Details. Both now show the
  Received in ledger's line: SI/0415 untouched reads "Cash: balance now 78,337.50 Dr, after saving 78,337.50 Dr";
  3 pickaxes, 76,321.50 Dr after; a new cash sale of 2 sprayers on 21 Nov, 81,382.50 Dr after
  (`ledgerly-app/tests/s55_cash_sale_balance.rs`, derived by hand from the sample). A zero balance reads "nil" in
  the mock too, as the engine's.
- **FIXED (round s53, mock)** the mock's payment and receipt states on a bank account showed no Inst
  No. or Inst date unless one was filled, while the app's head asks both after the Mode of every
  bank account (round s32, help.tallysolutions.com/record-payment-transactions/, read 2026-12-06).
  The mock now shows them, blank with their placeholders.
- **FIXED (round s53, capture)** the app captures `payment.default`, `payment.cost-centres`,
  `payment.bill-wise`, `payment.overdraft`, `payment.create-ledger` and `receipt.default` typed the first ledger and the
  rest into Inst No. and Inst date (`payment.cost-centres`: "6500Pune4000Nashik2500 is not a
  date"); they now pass the two blank, as the mock leaves them.
- **FIXED (round s53, mock)** `sales-invoice.alter-forex` had a subtitle of its own; it now reads
  as every alteration's ("Ctrl+A saves the change; the number stays"), the app's.
- **FIXED (round s54)** while the cost centres of a line are open (`payment.cost-centres`,
  `payment.alter-cost-categories`) the app dropped the account's "balance now" line, because it
  asked the engine about the voucher as it stands and the line's parts are not accepted yet; the
  mock keeps the line. The balance now does not depend on the lines: while the voucher does not
  build, the screen asks `Api::balance_on` (the trial balance's closing balance of the account on
  the voucher's date). The answer is kept for the account, the date and the books it was asked
  over (`AppCtx::books_serial`, which the shell raises with every load), so books changed by a
  save here or on another computer while the pop-up stays open are asked again; it is forgotten as
  soon as the voucher builds (`ledgerly-sample/tests/s54_balance_on.rs`,
  `ledgerly-app/tests/s54_cost_popup_balance.rs`: Saptagiri 7,27,524.50 Dr on 20 Nov, derived in
  `s9_bank.rs`; 7,12,664.50 once a second 14,860.00 payment is saved). The bill-wise pop-up keeps
  the line the same way (`payment.bill-wise` capture). The foot box ("Balance after") still waits for the voucher, as the mock hides it
  under the popup. The same answer gives the line once the account is chosen and before the lines
  build, as the mock's payment states show it whenever an account is chosen.
- **FIXED (round s53)** with the cost centres open the app shut the voucher's Save while the mock's
  `payment.cost-centres` and `-alter-cost-categories` showed it enabled, and Ctrl+A in the popup
  tried to save the whole voucher and was refused. The product's payment page: "Press Ctrl+A to
  save the Cost Centre Allocations screen", then "Press Ctrl+A to save the Payment voucher"
  (help.tallysolutions.com/allocate-payments-to-cost-centre/, read 2026-12-08). Ctrl+A in the
  popup now accepts the parts and a second Ctrl+A saves the voucher
  (`ledgerly-app/tests/s53_cost_ctrl_a.rs`); the mock shuts the voucher's Save while the popup is
  open, as the app does.
- **FIXED (round s53)** found in the new `stock-journal.alter-mfg` capture: a manufacturing journal
  open for alteration with a Source rate typed again kept Save shut, where the mock's
  `stock-journal.alter-mfg` and `-alter-mfg-additional` show it enabled. The gate asked the engine
  about the inputs with the Destination not yet worked out ("Lateral offcut holds 0.00 but its % of
  Cost Allocation (5%) of the Effective Cost 15960.00 is 798.00"), while Ctrl+A has the engine work
  the journal out first (round s34). The gate now asks about the engine's working, as the save posts
  it (`ledgerly-app/tests/s53_alter_mfg_shown.rs`).
- **FIXED (round s53)** in the same captures: the Destination rates of a manufacturing journal in
  alteration read `7429` and `391` and its additional cost `800`, beside Source rates written
  `3,120.00`; they now read as the mock writes a figure not being typed (`7,429.00`, `800.00`). The
  foot carries the mock's note for a manufacturing journal.
- **FIXED (round s53, capture)** the app captures `contra.default` and `contra.forex` typed the next
  text into the bank details that open after a bank line's amount (round s32): "CashCash deposited
  into the Saptagiri account" stood in the Transaction type. The capture now types Other there and
  passes Inst No. and Inst date, as the mock's `contra.bank-details` does.
- Round s52: a full `node capture.mjs` refresh made the mock captures current (`--check` passes).
- The mock captures' manifest was already stale at the start of round s51 (`capture.mjs --check`;
  its source hash matched neither b8aab0a2 nor later): only the changed state was recaptured with
  `--only`, which does not refresh the manifest.

## Round s105 (2026-12-20): a debit note raised on a customer

- **BUILT (round s105)** a debit note raised on a customer's invoice
  (CGST Act s.34(3): the invoice's value or tax was too low). The voucher says so with a stated
  fact (`RareFields.customer_debit_note`, set by Alt+U on a debit note); it is never worked out
  from the party. A purchase return is the same voucher type without the fact and is unchanged in
  its stored form and in every return. The customer is debited, the sales ledger and the tax
  ledgers credited; the original invoice's number and date are kept (Rule 53(1A)); the screen
  takes the amount as one line with no quantity and no rate and refuses a quantity (a price rise
  moves no stock). The engine taxes it as a supply by the company.
  Returns: GSTR-1 Table 9B (a registered recipient, note type Debit; an unregistered recipient of
  a B2CL invoice, as an unregistered note of type B2CL), Table 7 for a B2CS invoice (net of debit
  and credit notes, GST Council flyer chapter 33), Table 13 as a debit note, and GSTR-3B 3.1(a)
  in the month of the note (s.34(4)), so the two returns agree. Print is titled Debit Note.
  Sources read 2026-12-20: tutorial.gst.gov.in GSTR-1 and GSTR-3B pages, the CGST Act text and
  Rules (Rule 53) from cbic-gst.gov.in, the GST Council flyer, and the product's two pages on a
  debit note for a price rise.
- **BUILT** (round s110; was NOT BUILT) Table 12 (HSN summary) is net of
  credit notes, and a customer's debit note adds its value and tax (FORM GSTR-9, instructions for
  tables 17 and 18; GSTN advisory of 25 April 2025). **REFUSED** the JSON file of a month where a
  row falls below zero; the row is shown.
- **BUILT** (round s111) a customer debit note on an export, an SEZ supply or a deemed export:
  Table 9B and GSTR-3B 3.1(b), or 3.1(a) for a deemed export (GSTN help pages, read 2026-12-25).
  **NOT BUILT, REFUSED naming the note** one that is nil-rated, exempt or non-GST, has two kinds of
  supply, is to a UIN holder, through an e-commerce operator, under reverse charge, in a
  composition company, not tied to exactly one invoice, whose invoice is not in a table, whose kind
  of supply, place of supply, tax heads or rate differ from the invoice's, or whose supply date is
  not its date.
- **BUILT** the debit note (DBN) e-invoice (round s107, see the item above). The customer's bill is
  settled as any bill (test written in round s106, `s106_customer_debit_cases.rs`, not run
  locally).
- **NOT VERIFIED** the keystroke for the voucher type: Alt+U is Ledgerly's own (F12 is the
  reverse-charge test's); no page read gives the product's key.

## Round s110 (2026-12-21)

What fits no section above.

### Several GSTINs in one company

- **BUILT, PARTLY** each GST voucher records its GSTIN, and tax, numbers, GSTR-1, GSTR-3B, GSTR-9,
  the 2B match and credit are kept per GSTIN (CGST Act s.25(4), read 2026-12-21).
- **BUILT** (round s111) each GSTIN after the first keeps its own address and PIN code, and the invoice print,
  delivery challan, e-invoice and e-way bill use those of the GSTIN on the voucher (CGST Rules 46(a)
  and 55(1)(ii); FORM GST INV-01 items 4.3 to 4.8; FORM GST EWB-01 note 5, read 2026-12-25). A
  missing or incomplete address is refused, naming the GSTIN and the screen it is entered on.
- **NOT BUILT** a trade name for each GSTIN (optional in FORM GST INV-01, item 4.2), and a dated
  change of address: a document printed again shows the address kept now, as for the first GSTIN.
- **NOT VERIFIED** the product's own fields for the address of a further GSTIN: the help page read
  (<https://help.tallysolutions.com/set-up-gst-details-in-company/>, 2026-12-25) names none. Alt+S
  and Alt+D there are Ledgerly's own.
- **BUILT** reverse-charge journals, payments and documents, the Rule 42 working and its marks, the
  input credit journal, and CMP-08 with its category, each for the GSTIN on the voucher (s111).
- **BUILT, PARTLY** an invoice between two own GSTINs (Schedule I para 2). The value is the user's,
  and the invoice records which part of rule 28 it rests on; nothing is valued here. The 180-day
  rule takes such a purchase as paid only when it owes nobody, with every credit on the company's
  own branch or capital account (rule 37(1), first proviso: "without consideration as specified in
  Schedule I"); a priced one is worked out from its bill like any other supplier's, and one with no
  bill is refused by name.
- **REFUSED** between own GSTINs: an invoice that does not say what its value rests on, a delivery
  note, a receipt or payment with GST, and a supply under reverse charge.
- **REFUSED** a composition GSTIN beside a regular one on the same PAN (s.10(2), proviso), and
  GSTINs whose categories are under different sub-sections, s.10(1) and s.10(2A).
- **DELIBERATE** Rule 42 marks and the composition category kept before a second GSTIN was added
  stay the first GSTIN's; another GSTIN is asked for its own.
- **NOT BUILT** the GST menu goes by the type of today: a quarter before a withdrawal from
  composition is read from the command line.
- **NOT VERIFIED** rule 28 was read in the CBIC copy of 1 June 2021; its later amendment on
  corporate guarantees was not read.
- **OPEN** the profit and loss account shows an invoice between own GSTINs as a sale and a purchase,
  as it is entered; it is not taken out of the company's turnover.
- **OPEN** (round s111) the sample company's journal JV/0030, which sets tax off in October 2026,
  also moves the tax inside the month's summary receipts out of Sales, so GSTR-1 of October holds it
  back by name, as in 1.1.0. Its invented history would have to be written as invoices.
- **OPEN** no mock state shows the GSTIN list of the bank dialogs and of CMP-08, or the rule 28 row.
- **BUILT, PARTLY** (round s111) a godown records the GSTIN its stock is under, or a State where the
  company has none, or a third party's place. A stock journal within one GSTIN is no supply.
- **REFUSED** a stock journal between two GSTINs, or between a GSTIN and a State without one (CGST
  Act s.25(4) and (5), Schedule I para 2, read 2026-12-25): when it is saved, and, for one saved
  earlier, in GSTR-1, GSTR-3B, GSTR-9 and CMP-08 of the GSTIN the goods left. It is not taxed, since the
  journal holds the cost and not the value of Rule 28, and is no tax invoice.
- **DELIBERATE** the returns name as not checked a journal with a godown that says nothing (in a
  company with several GSTINs), one dated before the GSTIN took effect, one whose goods go one way
  only, and one to or from a third party's place (s.143: the one and three year limits are not
  watched).
- **NOT BUILT** a sale or purchase that
  records one GSTIN and uses a godown of another is not noticed; the XML import and export have no
  tag for the godown's GSTIN (none on
  <https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-12-25).
- **OPEN** no mock state or capture shows the new row of the godown form.
- **DELIBERATE** a payment or receipt on a GST ledger from a bank line asks for the GSTIN (round s111).
- **NOT BUILT** the TDS statement leaves the optional GSTIN field blank. When several bank lines are
  made into vouchers at once, one GSTIN is chosen for all of those that need one.
- **DELIBERATE** one GST voucher that records no GSTIN holds back the returns of every period until
  it is recorded.
- **NOT VERIFIED** the tag `CMPGSTIN`, from the help's list of tags
  (<https://help.tallysolutions.com/what-are-the-changes-in-xml-tags/>, read 2026-12-21); no export
  carrying it was seen.
- **FIXED (round s111)** `sales-invoice.gstin-choose`, `.gstin-chosen` and `payment.gstin-choose`
  show the GSTIN row of the entry screens, and the captures of the GSTINs screen are taken.

### What round s111 left open

- **NOT DONE** the new screens of round s111 have been drawn and looked at only in part (the ledger
  form, the MSME bank rates and the MSME interest, at 1366 points, English, light). The rest, 1024
  and 1920 points, Hindi and the dark theme have not, and the captures do not have them.
- **NOT DONE** typing during a save that may ask about a party's credit limit is not held back, since
  the keys would answer the question: a voucher made from a bank line or from several, the forex
  adjustment, the stat payment and the payment of salary tax. A form of these that closes when it is
  saved takes with it what was typed meanwhile; a refusal keeps it. The two click-only answers of the
  composition category and the GST filing frequency are not held either. Voucher entry, item invoices
  and masters were read and found right, not tested again.
- **NOT DONE** the Balance Sheet of a company with a foreign currency, 1,000,000 vouchers and 2,000
  parties takes 0.8 s (it took 438 s); the design asks for 0.3 s. A register of a year in columns at
  that size takes 1.1 s, and the report screen's work for each frame on such a register was not
  measured or reduced.
- **NOT DONE** the older MSME dues and year-end reports show the bills of suppliers and need only the
  right to the Analysis Reports; those of round s111 need the Outstandings too.

### Credit limits per party

- **DELIBERATE** a voucher exactly at the limit is allowed, optional vouchers do not count, an
  altered voucher is counted once, and an import under the warn choice takes the voucher and says
  so. The help pages read do not settle these.
- **DELIBERATE** Enter does not answer the credit question: Y or N does.
- **BUILT** counting post-dated receipts before their date, a choice on the party's ledger, off by
  default
  (<https://help.tallysolutions.com/set-up-receivables-and-payables-tracking-in-tallyprime/>, read
  2026-12-25), and the limit on the ledger form (round s111).
- **DELIBERATE** with that choice only receipt vouchers count early, as the page names only them; a
  post-dated invoice still waits for its date. The choice is on the ledger form only, not on the
  Credit limits screen.
- **NOT BUILT** limits in a foreign currency: the older Credit Limits page (help.tallysolutions.com,
  te9rel66, read 2026-12-25) says "You can set the amount limits in foreign currency if required,
  for ledgers involving forex transactions", but not how a voucher in rupees, or at which rate,
  counts against one; and reading limits from an XML file or a pull (the tag has no source).

### Dues to micro and small enterprises

- **REFUSED** the year-end disallowance (1961 Act s.43B(h); 2025 Act s.37(2)(g)) of a bill whose
  TDS is entered by a separate journal, naming the bill.
- **BUILT, PARTLY** interest under s.16 (India Code, read 2026-12-25): whole months from the day
  after the last day to pay, at three times the bank rate the user enters. The Act does not settle
  part months, day count or rounding: the days after the last whole month are counted beside the
  interest, and a part of a paisa is left off, both said under the report.
- **REFUSED** the interest of a month in which the bank rate changes or has none, of a bill reduced
  by a debit note after it was due, and of an unpaid bill while a payment names no bill.
- **BUILT** sums of an earlier year deducted when paid (1961 Act s.43B(h); 2025 Act s.37(1),
  (2)(g)), from the vouchers in the books. **REFUSED** where the books leave it open: opening bills,
  no MSME details, a part payment of a bill with GST, a payment that names no bill.
- **BUILT** the MSME details on the party's ledger form; the form shows the newest entry, and
  entries are deleted on the MSME suppliers screen.
- **NOT BUILT** Form MSME-1. India Code has the form of 22 January 2019 (S.O. 368(E)) only; a 2024
  amending order is reported to have replaced it, and its official copy (mca.gov.in,
  egazette.gov.in) could not be opened.
- **NOT VERIFIED** MSMED Act ss.2(b), 2(n), 15, 16, 22 and 23 and clause (h) of s.43B (Finance Act,
  2023 s.13) are now read on India Code (2026-12-25). The opening words of s.43B are still from the
  ICAI reproduction, and the Income-tax Act, 2025 from the Gazette copy ICAI hosts: India Code has
  neither. Traders are left out on ICAI's account of the Ministry's memorandum of 1 September 2021.
  Judging the supplier's class on the day of acceptance is our own choice.

### Statements of account, reminders and balance confirmations

- **DELIBERATE** the letters are saved as PDF files and not sent, and are in English unless the
  company words them otherwise.
- **NOT VERIFIED** the keys (Alt+L, Alt+W, 1 to 3) are Ledgerly's own.
- **FIXED (round s111)** the mock has `party-docs.*` and the Alt+L button, with captures.

### The ledger's vouchers and the card beside them (`balance-sheet.ledger`)

- **DELIBERATE** the mock (index.html:1609) has the ledger's card at the right of its vouchers. The
  app puts it there only when the particulars keep 150 points, as on a 1920 window; on narrower
  ones (1024, 1280, 1366) the card is under the table, reached by the wheel or Tab; since round s111 a
  line under the table says so while the card is out of sight, and a click goes there. Beside the card
  a name was cut to "Sapta..." and the card's bills to "SI/0...". Coordinator's decision of
  2026-12-22. `ledgerly-app/tests/s110_figures_fit.rs`.
- **DELIBERATE** the edit log (`audit.default`) leaves out Reason, Field, Before and After while no
  line has anything in them, so its numbers, dates and times are whole on a 1024 window.
  `ledgerly-app/tests/s110_figures_fit.rs`.

### Checked against outside sources (round s111, read or run 2026-12-25)

What was worked out by hand, what an official tool passed, and what stays open. No tax adviser,
native reader or government body has approved any of it.

- **PASSED BY THE TOOL (round s111)** Protean's File Validation Utility 9.5 and 1.2 passed twelve
  statement files (Forms 26Q, 27Q, 27EQ, 140, 143, 144), nil challans and no-tax rows of Forms 26Q
  and 140 among them. Ten are Government offices paying by book entry. The run files held the sample
  TAN, office and receipt numbers Protean publishes; `ledgerly-tds/tests/s111_fvu/` has invented
  ones in their place and was not run. Form 138 passed only after an edit by hand.
- **NOT VERIFIED (round s111)** a statement of an ordinary company with a bank challan: the utility
  stops without the `.csi` file of a portal sign-in (T-FV-1041) and does not read those rows.
- **NOT BUILT (round s111)** a warning when under 85% of the PANs in a TCS statement are valid; the
  utility refuses the file (T-FV-4276).
- **OPEN (round s111)** the late fee in Form 138 (challan field 25) and the rate of Form 27Q and 144
  rows with surcharge: the utility takes either value, so it settles neither.
- **MATCHES THE SCHEMA (round s111)** GSTR-1 (v4.1, v4.0) and the Table 9A rows of GSTR-1A (v1.1),
  against GSTN's request schemas on developer.gst.gov.in. Versions 5.0 and 2.0 answered an error and
  were not read. The portal lists save calls for other returns too, so the lines above that say GSTN
  publishes no schema for GSTR-3B and GSTR-2B are to be looked at again there.
- **OPEN (round s111)** Table 12 below zero: the schema allows it, the offline tool's FAQ 29 does
  not. It stays refused.
- **NOT VERIFIED (round s111)** the e-invoice JSON against the NIC's schema and the e-way bill JSON:
  the NIC's pages could not be opened. The e-invoice's names and lengths match the notified form
  (notifications 60/2020 and 05/2026-Central Tax).
- **NOT BUILT (round s111)** the PF ECR and ESI contribution files.
- **FIXED (round s111)** Rule 42's total turnover left out table 3.1.1(ii), sales on which an
  operator pays the tax under s.9(5). CGST Act s.2(112) and CBIC Circular 167/23/2021, Sl. 4; the
  circular speaks of restaurants' aggregate turnover, and its use for F is our reading.
- **OPEN (round s111)** rounding of a Rule 42 or 37 share: ICAI's worked answer rounds to the rupee
  (law at 30-4-2026); the app refuses a share that is not whole paise, as most months give. For the
  owner to decide.
- **OPEN (round s111)** professional and technical fees together over Rs 50,000: ICAI's answer
  (tax year 2026-27) applies the limit to each; the app refuses. It also refuses an advance for
  goods with GST in it, for which ICAI prints an answer.
- **REFUSED (round s111)** ESI for wages up to Rs 176 a day in June to November 2026: the Rules of
  8-5-2026 supersede the 1950 Rules, which held the exemption, and no official text read says that it
  held until the notification of 20-11-2026, itself seen only in search summaries. From December the
  exemption rests on ESIC's page as read on 2026-11-30.
- **NOT VERIFIED (round s111)** the Rs 50 lakh test of Rule 86B leaves out s.9(5) sales, and TCS is
  taken on the price with GST: no official text read settles either.
- **NOT VERIFIED (round s111)** professional tax of every State but Maharashtra (its 2023 Act was
  read), the September 2026 PF split and the scrap reverse charge of November 2026 were compared
  with secondary sources only.
- **NOT BUILT (round s111)** GST on sales before 22-9-2025 (the old rates are pending), GST TDS
  under s.51 and GSTR-7, TDS on payments to partners, rent TDS before April 2025, TCS on motor
  vehicles, EPS after 58, interest under s.50 and late fees.
- **PARTLY VERIFIED (round s111)** a trial balance row with both sides: a vendor sample of 2009 has
  group rows with both columns, each the sum of the rows under it. No TallyPrime export was seen.
- **NOT VERIFIED (round s111)** `CMPGSTIN` is in the vendor's tag list and absent from its invoice
  sample; the spelling `LEDGSTREGDETAILS.LIST` was seen in two open-source packages only. No complete
  company export offered for reuse was found, and no sample has GST amounts.
- **NOT BUILT (round s111)** foreign amounts and alternate-unit quantities (`20 Nos = 2 Box`) in the
  XML import: a file lists the voucher, a pull stops at the first. A cancelled voucher in a voucher
  file is listed, not brought in. A plain invoice gives about 50 warnings, so one that matters is
  easily missed.
- **NOT VERIFIED (round s111)** the Hindi words for voucher, ledger, journal, trial balance, the
  TDS terms, professional tax and ई-बीजक have no official text behind them, and about 30 strings are
  doubtful (खाता or लेजर; one word for reversal; nil-rated and zero-rated). A native reader is needed.
- **OPEN (round s111)** `release.yml` sets a SignPath `connector-url` other than the action's default
  and no wait time, so a request not approved in ten minutes fails the job. SignPath's own pages could
  not be opened.
