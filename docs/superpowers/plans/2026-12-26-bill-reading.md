# Bill reading — plan, round s112

Owner's decision, 2026-12-26: start bill reading. A photo or PDF of a supplier's bill becomes a drafted
purchase voucher; a person confirms it before anything is saved. Only this assistant feature is worked
on. Plain-words entry, Ask your books and the bank suggestions stay as they are and stay hidden.

## Where it stands (read in the code, main 8b1e735d)

Built: the bill photo screen with its states, one gate for every read, drafts and decisions in the audit
log, the review queue, the local `ocrs` reader with a checksum-checked download, the cloud read with a
confirmation per document. `AI_IN_THIS_RELEASE` is `false`.

Missing, so that an ordinary bill cannot be read and posted:

1. The reader takes `Label value` on one line only. With the amounts in a column of their own it reads none.
2. No item rows, no table of tax per rate, no supplier's name unless a label stands before it.
3. PNG only. Phones make JPEG; suppliers e-mail PDF.
4. A GST purchase stays `Unsupported`: the place of supply is not asked, a supplier in another State is
   refused (the engine handles it now), and a party kept bill by bill is blocked for want of a bill.
5. No duplicate check, and the file is not kept with the voucher.
6. No measured result: spec 6.8 says no feature ships below its threshold.

## Rules that do not change

- The assistant transcribes; the engine computes; a person confirms. No figure on screen is worked out by
  the reader or the screen. A printed figure that disagrees with the engine blocks Accept.
- A value that is not certain is left out with the reason, or needs review. Never a guess, never a repair
  (`O` for `0`), never a sum of what was printed.
- Local by default. Nothing leaves the computer without the confirmation for that one document. Nothing is
  downloaded unless the person asks.
- Old company files, with drafts stored by earlier builds, open unchanged: new fields of a stored proposal
  have serde defaults and a test on an old proposal's JSON.
- Mock first for every new screen state.

## Split

**Reader** (`s112-reader`): `ledgerly-assist` (`ocr*`, `proposal.rs`, `cloud/bill.rs`), file opening, the
measured set. It owns `proposal.rs` and pushes the new draft fields first.

**Voucher** (`s112-voucher`): `ledgerly-assist/src/validate.rs`, `ledgerly-api`, `ledgerly-app`, the mock,
the release switch per feature.

New draft fields, all optional and transcribed with their source: on an item its HSN/SAC, unit, GST rate,
discount and the stock item it matched; on the draft the printed place of supply and round-off.

## Ready when

- The measured set (invented bills, expected values labelled by hand) has **no wrong value that is not
  marked for review**, and the share of fields read is published per layout.
- A registered company can take a local and an inter-State bill, with ledgers or with items, from the file
  to a posted voucher whose tax, input credit and bill reference are the engine's.
- The switch for bill reading is turned on only by the owner. The others stay off.
