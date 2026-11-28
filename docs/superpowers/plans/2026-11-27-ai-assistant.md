# The AI assistant (later release) — plan, round s21

Scope: the AI NOT BUILT entries of `design/PARITY-GAPS.md` ("Review queue, AI and privacy, Ask,
quick entry, bill photo", bank `ai-suggestions`, the day book's Origin badges). Spec section 6.8
"AI (R10)", section 9, and research `docs/research/10-legal-ai.md`.

The release switch `release::AI_IN_THIS_RELEASE` stays `false` on this branch: 1.0.x ships with no
AI. Everything below is reachable with the switch on (`release::set_ai_enabled(true)` on the UI
thread) and is tested that way; the 1.0.0 tests keep running with it off and stay unchanged.

## Rules that shape every round

- The assistant only drafts typed proposals (`VoucherDraft`, `MatchSuggestion`, `ReportQuery`,
  `MappingSuggestion`). The engine recomputes every figure; a person accepts each draft. A screen
  never shows a number the assistant worked out, and never subtracts or adds one itself: "after"
  figures come from the API (engine), or the row says why there is none.
- The assistant never posts, files or sends. Accept is a user action that the API turns into an
  engine post.
- Every AI event (draft stored, accepted, rejected, question answered, read failed, cloud consent)
  is an audited event in the company file and a row of the AI activity log.
- Local by default. Cloud is bring-your-own-key, opt-in, with redaction and a per-document consent.
  The key lives in the OS keychain only (`keyring` 4, already in the workspace and passing
  `cargo deny`); the company file never holds it. Opening a company touches no network.
- Nothing is downloaded and no real provider is called. Providers sit behind the existing
  `Proposer` seam. The local runner points at a model file the user chooses and has a typed
  "Not installed" state. A deterministic fake provider ("Fixed answers, test provider") feeds the
  real pipeline (recorded model text → `nl_entry`; recorded OCR lines → `ocr::read_bill`;
  → `validate`) for tests and captures; it is reachable only from tests and the capture example.
- Mock first: each state exists in `design/mock-v2` before the app draws it. The mock's
  `AI_IN_RELEASE` stays `false`; a page shows the later-release AI design with the hash parameter
  `ai=on` (as the AI-only states already do).

## Data (round A, used by every later round)

- One new store event, appended to the enum: `Event::AiActivityRecorded(AiActivity)`
  (`ledgerly-model::records`). CBOR writes variants by name, so old files and their hashes are
  untouched (`s11_event_compat`).
- `AiActivity { feature, provider, model_version, prompt_template_version, input_label,
  input_hash, kind }`, `kind` one of `DraftStored { proposal_json }`, `DraftAccepted { draft,
  voucher, human_edits_json }`, `DraftRejected { draft, reason }`, `Answered { output_json }`,
  `ReadFailed { reason }`, `CloudConsent { granted }`. A draft's id is the sequence number of its
  `DraftStored` record. A draft is open until an accept or reject names it.
- `Api::ai_drafts()` lists open drafts; `Api::review_queue()` lists them, and drops the
  `BillDraft` and `PlainWordsDraft` sources from `unlisted` only when the assistant can be on
  (a provider is attached). With no provider the 1.0.0 queue is unchanged.

## Rounds

**A. Draft store and the review queue drafts.** The event, `ai_drafts`, `record_ai_draft`,
`reject_ai_draft`, `accept_ai_draft` (validates through `ledgerly_assist::validate`, posts through
the engine, records the accept with the posted voucher id). Review rows for bill and plain-words
drafts with source, confidence and the engine's amount (or "none"). Y/Ctrl+A accept, N/Alt+D
reject (stored, not session-only, for drafts). Mock: `review.default` already shows drafts.

**B. AI settings.** Mock first: restore `ai-settings.local` and `ai-settings.cloud` (with
`ai=on`), correcting claims the app cannot back (the local panel shows the chosen model file and
whether it is there, not a size and version it cannot know). App: key store seam
(`KeyVault`: status, save, delete; OS keychain in `main.rs` only, an in-memory double in tests and
captures), cloud panel (endpoint, provider format, model, key Set / Not set, ask before each
document), local model rows (model file path, Not installed / Found with its size on disk, runtime
"not in this build"), per-feature switches stored as audited settings, and AI event rows from the
activity log. `set_ai_tier(Cloud)` is allowed once a key store is attached and a key is saved;
otherwise it stays `Unsupported` as in 1.0.0.

**C. Plain-words entry (`quick-entry.*`).** Proposal, Hinglish, unknown ledger, loading, rejected.
Text → provider → `NlEntry` → draft → `validate` → engine figures; the "after" balance comes from
the API. Accept posts; reject records a reason.

**D. Bill photo (`purchase-bill.*`).** Reading, proposal, low confidence, mismatch, duplicate,
cloud consent, error, accepted. OCR through the seam (fake provider returns recorded OCR lines;
the local runner is Not installed). The reader reads no item rows today: the item table is an
open question settled in this round (extend `ocr.rs` test first, or correct the mock and list the
gap). Cloud documents: `cloud.rs` refuses images (pixels cannot be redacted); the consent sends the
locally read, redacted text, and the mock wording is corrected to say so.

**E. Ask (`ask.*`).** Question → `ReportQuery` → the report engine runs it; the answer shows the
query and the engine's table, never a typed-in number. Low confidence and unsupported states.

**F. Bank AI suggestions, `gst.recon-explain`, Origin badges.** `MatchSuggestion` rows marked
"AI suggested" with confidence; the 2B explanation as a draft explanation over the two records;
the day book Origin cell reads the activity log (AI draft, accepted) for posted vouchers.

Each round: test first and seen failing, provenance on expected values, all five gates green
(fmt, clippy `-D warnings`, nextest, doc `-D warnings`, deny), commit, recapture the touched
states in light, dark and hc, build mock|app sheets (`design/app-captures/s21-<round>-sheet-N.png`,
untracked), look at each, update `PARITY-GAPS.md`.

## Owner decisions (2026-11-27, relayed by the coordinator)

- Local model: none for now. Local stays Not installed; no runtime, no model download.
- OCR: ocrs (pure Rust, MIT/Apache-2.0). Its model files (about 10 MB) are downloaded only when
  the user asks, from a fixed URL, with a checksum check; never during development.
- Cloud: the Anthropic Messages API with the user's own key (defaults `claude-sonnet-5-5` for bill
  reading, `claude-haiku-5-5` for plain words) and an OpenAI-compatible chat endpoint (base URL plus
  key). No other provider. Keys in the keychain; no network in tests. The AI-in-release switch
  stays false.

## Status (kept current each round)

- Round A: committed (draft store, provider seam, review queue drafts, `ai.review.default` mock
  state with the `ai=on` hash switch and its capture). Open: the bill-wise New Ref (round D).
- Round B: committed (key vault seam with `KeyringStore` in the real window and `MemoryVault` in
  tests and captures, cloud gating on vault + provider + saved key, local model file setting and
  Ctrl+O, per-feature switches, assistant log rows, mock states `ai.ai-settings.local` and
  `.cloud`). Open: a form to describe the provider and type the key is NOT BUILT (not an owner
  decision; the captures store the provider through the API); no local runtime (owner: runtime
  and model download).
- Round C: committed (`Api::ai_gate` and `Api::read_words`, the one gate rounds D-F reuse: tier,
  feature switch, provider status, Local with no runtime = Not installed; every read, refusal-free
  failure and draft logged; the AI half of Plain-words entry with proposal, unknown ledger,
  loading, rejected and not-installed states; the Prop footer now wraps its buttons instead of
  widening a narrow card). Open: the Hinglish state, the balance-after taxbox, reject reasons,
  Alt+C, Enter to the voucher form, Esc to cancel (PARITY-GAPS).
- Round C follow-up: committed (mock and app states idle, accepted, read-failed; the reject
  test checks the activity log; mutation: skipping the reject call fails it; the screen's own
  Accept guard on a blocked draft survives mutation because the engine blocks the accept too).
- Round D: API slice only, committed (`Api::read_bill_photo` through the same gate for bill
  reading: provider OCR lines, then `ocr::read_bill` against the masters, a purchase draft stored
  or a failed read logged, the image's SHA-256 and file name in the log). NOT BUILT: the bill
  photo screen and its mock states with `ai=on` (reading, proposal, low confidence, mismatch,
  duplicate, cloud consent, error, accepted), the bill-wise New Ref that leaves Rupa Polymers at
  "none", and the cloud-consent wording (cloud.rs refuses documents). Rounds E and F not started.
- After the merge into integration (1c765b0): `master_ledgers` returns `ApiError::AiBooksBlocked`
  for blocked books (test first, in-crate, seen failing); plain-words gaps closed: the account's
  balance now/after from `Api::balance_change`, the lock-date check line, the narration field, the
  "Try" sentences (mock changed first to ones the reader drafts), "High confidence" after the bars.
  Tests first, seen failing. Recorded: Test-provider chip, unknown-ledger balance, PY/0315 duplicate
  line and the "Why Rent" line (PARITY-GAPS).
- Round D screen: committed. `DraftEdits::line_ledgers` (the person's ledger for an open line,
  checked by the engine, logged), `BillRead::Cancelled` (a cancel before the provider runs stores
  and logs nothing), the bill photo screen with the assistant (choose, reading, ledger lines with
  boxes on the photo, rejected, error), PNG only. Mock states first; tests first, seen failing.
  NOT BUILT (PARITY-GAPS): item rows, accepted capture, place of supply, duplicate, cloud consent,
  JPEG/PDF, image store, Esc mid-read. Rounds E and F, and the key form, not started.
- Key form and owner cloud providers: committed. `ai.ai-settings.cloud-edit` (format, base URL,
  three model fields, masked key; Ctrl+A save, Alt+D delete key, Esc cancel), the key moved
  straight to the vault and never read back. `CloudAssistant` over the vault and a transport:
  Messages API (x-api-key, sonnet for bills, haiku for plain words) or an OpenAI-compatible base
  URL plus /chat/completions. Tests use a recording transport; no network. Cloud OCR stays refused
  (an image cannot be redacted; per-document consent is not built). The app does not yet attach
  the cloud assistant (PARITY-GAPS).
- Round E: committed. `Api::ask_books` (gate, provider query, the query checked against the
  question, resolved to an engine report, run by `Api::report`, every ask logged) and the Ask
  your books screen with the assistant (`ai.ask.idle`, `.result`, `.unsupported`, `.failed`; mock
  first, tests first and seen failing). The report names are listed in the cloud prompt
  (`ledgerly_assist::REPORT_NAMES`). A figure the cloud writes in prose never reaches the answer
  (tested with a Messages transport answering prose around the JSON). NOT BUILT: save as report,
  low confidence, Esc mid-question.
- Honesty notes (E): the API tests were seen failing at compile only; the app tests were seen
  failing 6 of 7 (the AI-off one passed on the old path). One app expectation was my own wrong
  derivation (Cash where the condensed trial balance shows Current Assets) and was corrected before
  green. 24 `lit` phrases of the new screen had no catalogue entry and only the full gate
  (`i18n_lit_phrases`) caught it; their 24 Hindi entries are unsourced. Closed in round G: an error
  from `Api::report` after the provider answered is logged as `NotRun` before it is returned
  (tested with a balance sheet dated before the books begin, which the report engine refuses with
  an error; a store failure itself cannot be made in a test, since the gate reads the log first).
- Round F (part): the day book Origin of a voucher posted by accepting a draft is the reader's AI
  badge ("Plain-words draft, accepted"; it showed "Typed" before, the test saw it), and the
  assistant's bank match suggestions run end to end behind the gate (`Api::bank_ai_suggestions`,
  `Api::accept_bank_ai_match`, `Api::bank_matches`; `AiProvider::match_bank_line` with a refusing
  default; the bank screen's worker shows, accepts and rejects them). NOT BUILT (PARITY-GAPS): the
  `bank.ai-suggestions` tab and card, a voucher or a ledger from a bank line, the cloud bank prompt.
- OCR models (owner: ocrs): committed. `ocr_models` (fixed files and URLs, Not installed while
  missing or unloadable, a checksum-checked download that refuses while no checksum is recorded),
  `cargo deny check` passes with ocrs. NOT BUILT: the ocrs reading adapter (ocrs has no
  confidence), the download button and model state on a screen; `gst.recon-explain` (needs a new
  typed proposal). Tests written first, seen failing at compile, the checksum check by mutation;
  no real model file was loaded, so real ocrs inference is unrun.
- OCR checksums: committed. The two SHA-256 the coordinator observed are the fixed checksums; the
  download refuses bytes whose hash differs. Honesty note: the earlier test "the download refuses
  while no checksum is recorded" was replaced (the decision changed the behaviour) by one that
  checks the refusal for a file with no checksum through `download_model`, plus a mismatch test
  over the fixed files; the two new tests were seen failing before the checksums were added.
- ocrs reading and needs review: committed. `OcrModels::read_png` (lines boxed by their
  characters, every value at the needs-review confidence) and `ledgerly_assist::review`
  (`needs_review`, `confirm`); `DraftEdits::confirmed` with the engine check blocking on any read
  field still unconfirmed. Real ocrs inference was run once by hand with the owner-fetched models
  (release build, about 1 s a bill): the `Label value` bill read line for line, a right-aligned bill
  split labels from amounts. The models folder was deleted after; the recorded outputs are test
  fixtures. Tests first, seen failing at compile.
- Needs-review screen (G): committed. `ai.purchase-bill.needs-review` on the bill photo screen:
  needs-review and you-confirmed tags, Confirm buttons, the waiting count, and the supplier GSTIN
  and printed tax rows (shown as "Not read" when absent, mock updated first). Honesty notes: the app
  tests use `confirm_field` rather than Tab and Space; the first app test's count was changed from 8
  to 7 when the unmatched line's ledger was taken out of the count to match the mock (the select
  covers it); the GSTIN and tax test was written first and seen failing.
  Follow-up: the engine check no longer asks to confirm the ledger of a line that names none (it
  blocks on the missing ledger instead, the same block as before the needs-review change), and the
  card shows the mock's OCR note with its keyboard path, tested by Tab to a Confirm and Space. Both
  tests were seen failing first. The source chip still names the attached provider ("Test
  provider" in the capture) where the mock says "OCR on this computer".
- Local bill reader: committed (API). `BillOcr` (info, status, PNG to OCR lines) is attached to
  the API like the key vault (`Api::attach_bill_ocr`); on the local tier with no provider attached,
  bill reading's gate asks it and `read_bill_photo` reads with it, logged as ocrs 0.14.0. Other
  features keep the local-model path. `OcrsReader` loads the models once, on the first status or
  read that finds both files, and keeps them. Tests use a recorded reader (no model is loaded);
  `OcrsReader` is tested over an empty folder and over files that are not models only, so real
  inference through it is unrun. Tests first, seen failing at compile; one test's setup was
  corrected before it first passed (the Cloud tier needs a key and settings to be chosen).
- Cloud bill read (s23 brief, item 1): committed. Mock states `ai.purchase-bill.cloud-send`,
  `.cloud-reading`, `.cloud-declined` first; `Api::read_bill_photo` returns `NeedsConsent` on the
  cloud tier, `send_bill_to_cloud` / `decline_cloud_bill` log the answer; both provider formats
  carry the text or the file; the app attaches the transport when a company opens. Honesty notes:
  the assist bodies and the API consent were written with their tests; `an_attached_transport_..`
  and `an_answer_for_an_image_that_cites_numbered_lines_is_refused` were seen failing first; the
  other API consent tests and the app screen tests (`s21_cloud_bill_screen`) were written after
  the code and checked by mutation (dropping the consent log fails two, logging a refusal as a
  grant fails one, skipping the cancel check fails one; Down doing nothing and Esc sending each
  fail one screen test). Sheet `s21-cloud-sheet-1.png`.
- gst.recon-explain (s23 brief, item 2): committed. `Proposal::ReconExplanation` (no amount: the
  record's key and a `DifferenceCause`), `DifferenceGaps` and `DifferenceCause::fits` in
  ledgerly-gst, `AiProvider::explain_difference` (cloud prompt `cloud-2b-explain-v1`, the answer a
  cause name only), `Api::explain_2b_difference`, `explanation_view` (recomputed figures, or
  stale) and `accept_2b_explanation` (posts nothing). The screen: X on a value-differs row, the
  asking state with Esc to stop, the card (sentences are templates over the engine's figures),
  Ctrl+A / Alt+D / Esc. Mock state `gst.recon-explain-asking` added first. Honesty notes: the API
  and app tests were written just before their code and seen failing at compile only; checked by
  mutation (API 5 of 5 caught; app 5 of 5: a wrong total, a sentinel number put into the card,
  the Esc arm removed, every row explainable, accept and reject swapped). The draft fix of the
  mock's card is not built (DELIBERATE in PARITY-GAPS). Sheet `s21-explain-sheet-1.png`.
- bank.ai-suggestions (s23 brief, item 3): committed. The bank screen's AI suggestions tab (A),
  filtered to the assistant's lines, and its proposal card with the engine's figures and checks;
  Y / N (and Ctrl+A / Alt+D) decide. The capture fixture moves RC/0219 to 14 Nov and gives it NEFT
  bank details (the seed leaves them off uncleared lines, so its match could not be confirmed;
  PARITY-GAPS). Honesty notes: the four tests (`s23_bank_ai_tab`) were written before the code but
  first run after it, so none was seen failing on the missing feature; one failed on first run
  and showed the bank-details gap. Mutation: 5 of 6 caught (no filter, no Y, wrong days, N
  accepting, both A gates removed); removing only the `set_tab` guard survives, since the A key
  and the tab strip are gated too. The 2B card's head chips now take rows of their own: four on
  one row widened the card past its column in the 1280-wide capture.
- Not built at the end of round s23 (s23 brief, item 4; time ran out in this round, each is
  listed in PARITY-GAPS): Ask save as report, low confidence and Esc during a question (ask_books
  has no cancelled answer yet, so the screen cannot say nothing was kept); the bill photo's item
  rows, place of supply, duplicate check and JPEG/PDF (JPEG needs the image crate's jpeg feature
  and a cargo deny run); the bank's new-ledger suggestion, a voucher from a bank line and the
  cloud bank prompt.
- Not built at the end of round s21 (reasons in PARITY-GAPS): `gst.recon-explain` (built in s23, above); the
  `bank.ai-suggestions` tab, card and capture (no room left in this round; a capture also needs a
  sample line the assistant could match, which Godavari lacks);
  the remaining Ask, bill-photo and bank items already listed as NOT BUILT.
- OCR model state and download (settings): committed. Mock states `ai.ai-settings.local`,
  `.local-downloading`, `.local-ready`, `.local-download-failed` were added first (hi.js
  regenerated). The app's `OcrSetup` (models folder, reader maker, fetcher) is registered by the
  real window (`ocr-models` under the config folder, `OcrsReader`, `UreqModelFetch`) and by the
  capture tool (a fixed-status reader, a fetcher answering fictional bytes or held); tests hand
  the screen their own. Opening a company attaches a reader that loads nothing. The download runs
  on its own thread only when pressed; a kept download attaches a fresh reader and reads the
  settings again. Tests (`s21_ocr_download`, written first, seen failing at compile): no fetch on
  load or over 50 frames, the fixed first URL on a click, the downloading state while the fetch is
  held, a mismatch keeps nothing and offers the download again, a ready reader shows no button.
  A successful download cannot be tested (no bytes but the real files match the checksums), so the
  path from a kept download to a loading reader is unrun. Sheet `s21-ocr-sheet-1.png`.
  Honesty note: the local-reader commit before this one was made without the gates and has one
  clippy error in its test (`assert!(..is_empty())`); this commit fixes it (`assert_eq!` on the
  length, the same check). The gates pass on this commit.
- s19 flake: fixed (test only). Cause: `s19_cold_start_smoke` left its wait as soon as a
  `.ledgerly` file existed, but `SqliteStore::create` makes the file before the job writes the
  company into it, and the test then waited a fixed 200 frames of 5 ms before `Api::open`. On a slow
  disk the job was still writing and the open failed with `NotACompanyFile`. Reproduced every time
  by delaying each fsync 700 ms with strace fault injection (CPU and I/O load alone did not); the
  old test failed there, the new one passes there (11 s) and normally (1 s). The wait now runs,
  within the same 120 s deadline, until the shell has opened the company (its books name it and its
  AI tier is read), and checks the shell's tier is Off; the file assertions are unchanged.
  `s19b`'s keys test waited 200 x 2 ms without checking the screen loaded (under load it could pass
  without testing anything); it now waits like its sibling and asserts the load.
- Honesty notes (F): the API and app bank tests were written first and seen failing (API at compile,
  app 3 of 4; the AI-off one passed on the old path); the Origin unit test was seen failing at
  compile only. One API test fixture was corrected (an alteration must keep the voucher number).
- Honesty notes (C): the app tests' sentence helper was changed to wait for the ready hint
  instead of "Read as:" (the test typed before the gate read Ready); the screen tests were written
  before the screen and seen failing, the accept transition checked by mutation.
- Honesty notes (B): the Ctrl+O and vault hand-over tests were written after the code and checked
  by mutation; `w4_ai_settings` had its local-panel key list updated to the mock's new Ctrl+O entry
  (the mock changed in this round; the assertion is as strict as before).
- Honesty notes: round A's API tests (`s21_ai_drafts`) were written after the code and checked by
  mutation (ignoring decisions fails two); the app row test (`s21_review_drafts`) and the provider
  tests were checked failing by mutation too. Two 1.0.0 test files (`tally-bridge/tests/w3_import.rs`,
  `app/tests/i18n_ai.rs`) were touched for compile only (a new enum arm, a new struct field). The
  commit trailer names Claude Opus 5.5, the session's model, where the brief's template says Sonnet.
