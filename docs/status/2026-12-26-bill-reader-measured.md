# The bill reader, measured (round s112, 2026-12-26)

What the reader takes from a supplier's bill, field by field, against values written by hand.
`crates/ledgerly-assist/tests/s112_measured.rs` makes these tables; run it with
`cargo test -p ledgerly-assist --test s112_measured -- --nocapture --test-threads=1`.

## In short

| | Read right | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|
| PDF with a text layer, layouts the reader was written for | 98% | 0 | 0 |
| PDF with a text layer, three designs it was not | 65% | 0 | 0 |
| **Real `ocrs`, pictures not used while the reader was worked on** | **57%** | 3% | 0 |
| Real `ocrs`, pictures the reader was worked on with | 65% | 3% | 0 |

## What this is, and is not

- The bills are **drawn by us, not real photographs or scans**. Every company, GSTIN and figure is
  invented. The photo-like pictures are made from the drawings: turned, blurred, unevenly lit, noisy,
  JPEG. No real photo was read, so how the reader does on one is **not known**.
- `ocrs` 0.14.0 was run on them with its two model files (`examples/bill_ocr.rs`, by hand). Before
  that the photos were simulated, and **the simulation was far too kind**: 88% read, where the real
  engine gave 33% at first. What was then changed is general (below), not fitted to a picture.
- The first set and the reader were written by the same hand. The three PDF designs and the pictures
  numbered 7 to 9 were made after the reader, and say more about a bill it has not met.

A value is **wrong** when it differs from what a person reads there, or when the bill prints none.
It is **marked** when it waits for the person's confirmation. Every value from OCR is marked, whatever
it is, since `ocrs` gives no confidence: for pictures the last column is 0 by that rule, and the
column to watch is the one before it. In the PDF tables it is a result.

**Wrong and not marked: 0 in every table.** A test holds it there.

## Real `ocrs`, on pictures not used while the reader was worked on

The 31 bills (34 pages) in another font (Liberation Serif), at other sizes, turns, blur and light.

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| 7 fresh clean 250 dpi | 576 | 335 (58%) | 335 | 214 | 27 | 0 |
| 8 fresh photo 220 dpi | 576 | 340 (59%) | 340 | 215 | 21 | 0 |
| 9 fresh photo 170 dpi | 576 | 311 (53%) | 311 | 256 | 9 | 0 |
| **all** | 1728 | 986 (57%) | 986 | 685 | 57 | 0 |

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| labels left | 78 | 54 (69%) | 54 | 21 | 3 | 0 |
| amounts right | 78 | 40 (51%) | 40 | 38 | 0 | 0 |
| two-column head | 252 | 149 (59%) | 149 | 88 | 15 | 0 |
| several rates | 225 | 150 (66%) | 150 | 66 | 9 | 0 |
| inter-State | 156 | 79 (50%) | 79 | 75 | 2 | 0 |
| bill of supply | 150 | 120 (80%) | 120 | 27 | 3 | 0 |
| service, SAC | 117 | 74 (63%) | 74 | 38 | 5 | 0 |
| discount, round-off | 189 | 126 (66%) | 126 | 55 | 8 | 0 |
| Hindi and English | 159 | 34 (21%) | 34 | 124 | 1 | 0 |
| multi-page | 324 | 160 (49%) | 160 | 153 | 11 | 0 |
| **all** | 1728 | 986 (57%) | 986 | 685 | 57 | 0 |

## Real `ocrs`, on the pictures the reader was worked on with

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| 1 clean 300 dpi | 576 | 343 (59%) | 343 | 210 | 25 | 0 |
| 2 clean 200 dpi | 576 | 378 (65%) | 378 | 179 | 19 | 0 |
| 3 clean 150 dpi | 576 | 345 (59%) | 345 | 215 | 16 | 0 |
| 4 photo 300 dpi | 576 | 437 (75%) | 437 | 117 | 22 | 0 |
| 5 photo 200 dpi | 576 | 355 (61%) | 355 | 210 | 11 | 0 |
| 6 photo 150 dpi | 576 | 397 (68%) | 397 | 159 | 20 | 0 |
| **all** | 3456 | 2255 (65%) | 2255 | 1090 | 113 | 0 |

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| labels left | 156 | 111 (71%) | 111 | 40 | 5 | 0 |
| amounts right | 156 | 96 (61%) | 96 | 58 | 2 | 0 |
| two-column head | 504 | 370 (73%) | 370 | 101 | 33 | 0 |
| several rates | 450 | 346 (76%) | 346 | 84 | 20 | 0 |
| inter-State | 312 | 204 (65%) | 204 | 102 | 6 | 0 |
| bill of supply | 300 | 236 (78%) | 236 | 51 | 13 | 0 |
| service, SAC | 234 | 165 (70%) | 165 | 62 | 7 | 0 |
| discount, round-off | 378 | 228 (60%) | 228 | 144 | 6 | 0 |
| Hindi and English | 318 | 76 (23%) | 76 | 242 | 0 | 0 |
| multi-page | 648 | 423 (65%) | 423 | 206 | 21 | 0 |
| **all** | 3456 | 2255 (65%) | 2255 | 1090 | 113 | 0 |

**Time.** Release build, 4 processors, no graphics card: 0.9 to 1.6 seconds a page (the middle page of
each kind), the longest 2.7.

**Hindi does not come through.** The models return Latin letters or question marks for Devanagari
(`कुल योग / Grand Total` came back as `?/Grand Total`). A label printed in English beside the Hindi
is often still found; one in Hindi alone never is, and bilingual table headings mostly fail, so such
bills read at 21% and 23%.

**What `ocrs` gets wrong most.** It returns the thousands comma as a full stop (`17.700.00`), drops the
decimal point (`85.50` as `8550`), loses the first digit (`12,020.00` as `2,020.00`), and reads `1` for
`4`, `E` for `F` and `0` or `O` for `Q`. Each is a figure that looks right: the person must compare every value
with the picture. The invented GSTINs, five Z in a row, are harder for it than real ones would be.

**What was changed for it.** Points are read as commas where the figure can be no other
(`17.700.00`, never `17.700`), only on text that waits for the person; look-alike letters are taken as
one when a label is compared, never in a value; a heading's `%` that came apart is put back; a figure
right under its own heading is kept when another in its row has none; large pictures are made smaller
first. Rows are paired on a page that may be tilted only when two measures of the tilt agree. Before,
some small pages had every figure read for the label a row away; none did in the last runs. When they
disagree the page's amounts are left out, which is most of what `amounts right` loses.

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

Lines made by the test from the drawn text, with a fixed seed. Kept because the tests run them with no
model files; they flatter the reader (see above).

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| labels left | 156 | 128 (82%) | 128 | 27 | 1 | 0 |
| amounts right | 156 | 96 (61%) | 96 | 57 | 3 | 0 |
| two-column head | 504 | 443 (87%) | 443 | 50 | 11 | 0 |
| several rates | 450 | 368 (81%) | 368 | 79 | 3 | 0 |
| inter-State | 312 | 276 (88%) | 276 | 26 | 12 | 0 |
| bill of supply | 300 | 271 (90%) | 271 | 20 | 9 | 0 |
| service, SAC | 234 | 205 (87%) | 205 | 26 | 3 | 0 |
| discount, round-off | 378 | 322 (85%) | 322 | 51 | 5 | 0 |
| Hindi and English | 318 | 214 (67%) | 214 | 98 | 6 | 0 |
| multi-page | 648 | 580 (89%) | 580 | 60 | 8 | 0 |
| **all** | 3456 | 2903 (83%) | 2903 | 494 | 61 | 0 |

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| clean | 576 | 554 (96%) | 554 | 21 | 1 | 0 |
| tilted 1.1 degrees | 576 | 539 (93%) | 539 | 36 | 1 | 0 |
| tilted 2 degrees back | 576 | 544 (94%) | 544 | 31 | 1 | 0 |
| lines cut | 576 | 417 (72%) | 417 | 151 | 8 | 0 |
| 1% misread | 576 | 490 (85%) | 490 | 68 | 18 | 0 |
| all of it, 3% misread | 576 | 359 (62%) | 359 | 187 | 32 | 0 |
| **all** | 3456 | 2903 (83%) | 2903 | 494 | 61 | 0 |
