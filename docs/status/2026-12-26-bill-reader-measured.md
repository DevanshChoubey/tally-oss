# The bill reader, measured (round s112, 2026-12-26)

What the reader takes from a supplier's bill, field by field, against values written by hand.
`crates/ledgerly-assist/tests/s112_measured.rs` makes these tables; run it with
`cargo test -p ledgerly-assist --test s112_measured -- --nocapture --test-threads=1`.

## What this is, and is not

- The bills are **drawn, not scans of real ones**. Every company, GSTIN and figure is invented.
- **`ocrs` was not run on them.** The model files were not there. The photo tables use lines made by
  the test: the drawn text with boxes, tilted, cut at word spaces and misread at a fixed rate, with
  a fixed seed. They measure the bill reader given such lines, not the OCR engine. How `ocrs` does
  on a real photo is **not known**.
- The first set and the reader were written by the same hand, so its share is what the reader does
  on layouts it was written for. The three designs further down were made after it, and say more
  about a bill it has not met.

A value is **wrong** when it differs from what a person reads there, or when the bill prints none.
It is **marked** when it waits for the person's confirmation. Every value from OCR is marked, whatever
it is, since `ocrs` gives no confidence: in the photo tables the last column is 0 by that rule, and
the column to watch is the one before it. In the PDF tables it is a result.

**Wrong and not marked: 0 in every table.** A test holds it there.

## PDFs with a text layer: 31 bills, 10 layouts

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| labels left | 26 | 25 (96%) | 0 | 1 | 0 | 0 |
| amounts right | 26 | 25 (96%) | 3 | 1 | 0 | 0 |
| two-column head | 84 | 84 (100%) | 4 | 0 | 0 | 0 |
| several rates | 75 | 75 (100%) | 3 | 0 | 0 | 0 |
| inter-State | 52 | 52 (100%) | 3 | 0 | 0 | 0 |
| bill of supply | 50 | 49 (98%) | 2 | 1 | 0 | 0 |
| service, SAC | 39 | 39 (100%) | 3 | 0 | 0 | 0 |
| discount, round-off | 63 | 61 (96%) | 17 | 2 | 0 | 0 |
| Hindi and English | 53 | 52 (98%) | 15 | 1 | 0 | 0 |
| multi-page | 108 | 108 (100%) | 17 | 0 | 0 | 0 |
| **all** | 576 | 570 (98%) | 67 | 6 | 0 | 0 |

Left out: a date with a two-digit year; a round-off that does not say which way it goes; two discounts
under a heading that says neither per cent nor amount; two supplier names where another line of the
heading could be the name.

## Designs the reader was not written for: 3 PDFs printed by a browser

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| INV-000123 | 22 | 11 (50%) | 1 | 11 | 0 | 0 |
| A-1187 | 20 | 17 (85%) | 2 | 3 | 0 | 0 |
| PS/26-27/09 | 13 | 8 (61%) | 0 | 5 | 0 | 0 |
| **all** | 55 | 36 (65%) | 3 | 19 | 0 | 0 |

Left out, mostly for want of a known label or heading: a trader's `Net Amt`, `Sub Total` followed by
`IGST5 (5%)`, `Amount` in a table that also prints tax, a unit under the quantity, a month-first date,
a supplier under `From`. The first bill also counts four lines of its totals as item rows; they are
reported as rows not read.

## Simulated OCR lines: the 31 bills, 6 photos of each

By layout:

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| labels left | 156 | 136 (87%) | 136 | 19 | 1 | 0 |
| amounts right | 156 | 135 (86%) | 135 | 17 | 4 | 0 |
| two-column head | 504 | 474 (94%) | 474 | 23 | 7 | 0 |
| several rates | 450 | 375 (83%) | 375 | 71 | 4 | 0 |
| inter-State | 312 | 280 (89%) | 280 | 22 | 10 | 0 |
| bill of supply | 300 | 273 (91%) | 273 | 18 | 9 | 0 |
| service, SAC | 234 | 217 (92%) | 217 | 16 | 1 | 0 |
| discount, round-off | 378 | 333 (88%) | 333 | 41 | 4 | 0 |
| Hindi and English | 318 | 237 (74%) | 237 | 75 | 6 | 0 |
| multi-page | 648 | 601 (92%) | 601 | 41 | 6 | 0 |
| **all** | 3456 | 3061 (88%) | 3061 | 343 | 52 | 0 |

By photo:

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| clean | 576 | 561 (97%) | 561 | 14 | 1 | 0 |
| tilted 1.1 degrees | 576 | 554 (96%) | 554 | 21 | 1 | 0 |
| tilted 2 degrees back | 576 | 556 (96%) | 556 | 19 | 1 | 0 |
| lines cut | 576 | 561 (97%) | 561 | 14 | 1 | 0 |
| 1% misread | 576 | 465 (80%) | 465 | 93 | 18 | 0 |
| all of it, 3% misread | 576 | 364 (63%) | 364 | 182 | 30 | 0 |
| **all** | 3456 | 3061 (88%) | 3061 | 343 | 52 | 0 |

The wrong values are misread characters that still make a value (`7120` for `1,120`), and Hindi words,
which a Latin-letter engine returns as nonsense. No figure was read for the wrong label.
