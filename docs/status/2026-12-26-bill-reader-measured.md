# The bill reader, measured (round s112, 2026-12-26)

What the reader takes from a supplier's bill, field by field, against values written by hand.

## The honest figure

| | Printed | Read right | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|
| **PDFs in eleven designs never tuned for, each measured once** | 177 | **78 (44%)** | 4 | **4** |
| The same designs as pictures, real `ocrs` | 708 | 208 (29%) | 31 | 0 |
| PDFs in ten layouts the reader was written for | 576 | 570 (98%) | 0 | 0 |
| Those bills as pictures not used for the work, real `ocrs` | 1,728 | 980 (56%) | 53 | 0 |

On a bill it has not met the reader takes **under half** of what is printed from a PDF and under a third
from a picture. What it does not take it leaves out, and not always with a reason: for a label it does not
know, or when it finds no item table (`item_rows` is `None`), it says nothing, so the screen must. The 98% is for bills like the ones it was written for.

**The four wrong and not marked** came in the first six of the eleven: a table's column headed `From`
taken for the supplier's block, two item names cut in two, and a round-off of 0 rupees 40 paise read as
40 rupees. So the claim that nothing wrong goes unmarked had held only on known layouts. The rule was
then changed (below) and five more designs were drawn and measured once: **0 of 73 wrong and not
marked**, 28 read right. That is a small sample, not a proof.

## What this is, and is not

- All bills are **drawn by us, not real photographs or scans**; every company, GSTIN and figure is
  invented. The photo-like pictures are made from the drawings: turned by 0.6 to 3 degrees, blurred,
  unevenly lit, noisy, JPEG. How the reader does on a real bill is **not known**.
- `ocrs` 0.14.0 was run with its two model files by `examples/bill_ocr.rs`, by hand. The tests use
  recorded outputs. Pictures simulated by the tests flatter the reader and are not reported here.
- **Wrong** is a value that differs from what a person reads, or one read where the bill prints none.
  **Marked** is one that waits for the person's confirmation.

## When a value keeps its confidence

The characters of a PDF's text layer are certain; which label they belong to is not. A value is kept
without a confirmation only when it stands in one text with its label (`Invoice No: KS/42`), or when the
bill's own sums bear it out: taxable value, tax and round-off that make the total, heads that make the
total tax, a quantity and rate that make the amount. A GSTIN beside its label is kept too: its check
character holds. Every other value waits, and so does every item row. Everything from OCR waits.

## What a person can let through

Values read by `ocrs` that are wrong and wait for a click, over 323 pictured bills (5,892 values):

| Kind | Count | Such as |
|---|---:|---|
| item name | 71 | `LED strip` as `IFD strip` |
| unit | 56 | `Kg` as `Ka`, `Nos` as `NoS` |
| row figures | 27 | 40 as 10, 45.50 as 4550, `₹1,800` as 31,800 |
| invoice number | 19 | `VF-0093` as `VE-0093`, `TC/Q1/09` as `TC/01/09` |
| supplier's name | 10 | `Nilgiri` as `Nilairi` |
| HSN | 5 | 4820 as 1820 |
| totals and tax | 5 | 14,750.00 as 4,750.00; what the checks below could not judge |
| date, GSTIN, place of supply | 0 | misread ones do not parse, or fail the check character |
| **all** | 193 | |

**Nothing recomputes an invoice number, a date, a name, a unit or an HSN.** The engine compares the tax
and the totals only. A wrong invoice number also defeats the duplicate check and the match with
GSTR-2B. The screen must show the picture beside each value, and these above all.

What a sound rule can catch is refused, said, and never corrected: a GSTIN whose check character does not
fit; a taxable value, tax and total that do not agree; CGST and SGST that differ; heads that do not make
the total tax; a total or taxable value below one of its own rows; a quantity and rate that do not make
the amount; a place of supply in another State beside CGST; a date before 1 July 2017 on a bill with a
GSTIN; an invoice number rule 46(b) does not allow. A rule can judge only what was read: with one figure
missing the others pass.

## Eleven designs never tuned for: PDFs

The first six, measured once on the reader as it stood at commit 1f3a4030:

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| pharmacy wholesaler | 21 | 5 (23%) | 1 | 16 | 0 | 0 |
| transporter | 8 | 4 (50%) | 0 | 3 | 0 | 1 |
| manufacturer's grid | 22 | 6 (27%) | 0 | 16 | 0 | 0 |
| thermal receipt | 16 | 11 (68%) | 1 | 3 | 0 | 2 |
| hosting invoice | 17 | 12 (70%) | 0 | 4 | 1 | 0 |
| rupees and paise apart | 20 | 12 (60%) | 10 | 7 | 0 | 1 |
| **all** | 104 | 50 (48%) | 12 | 49 | 1 | 4 |

Five more, measured once after the rule above was brought in:

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| textile wholesaler | 20 | 6 (30%) | 3 | 14 | 0 | 0 |
| letter | 7 | 1 (14%) | 0 | 6 | 0 | 0 |
| commission agent | 14 | 7 (50%) | 4 | 6 | 1 | 0 |
| retail, prices with tax | 17 | 12 (70%) | 9 | 5 | 2 | 0 |
| printing press | 15 | 2 (13%) | 2 | 13 | 0 | 0 |
| **all** | 73 | 28 (38%) | 18 | 44 | 3 | 0 |

Read now, after the mending, the first six give 53 of 104 and none wrong and not marked; that is no
measure, since they had been seen. Left out for want of: a label the reader knows (`Inv.Dt`, `Dt.`,
`Total Bill Amount`, `NET TOTAL`), a table heading it recognises (those of the pharmacy, the
manufacturer, `Quality`, `Commodity`, `Particulars of Printing`), one name in the heading, rupees and paise in one
column, a date with four digits in its
year and no time after it.

## The eleven designs as pictures, real `ocrs`

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| a clean 200 dpi | 177 | 49 (27%) | 49 | 124 | 6 | 0 |
| b clean 300 dpi | 177 | 44 (24%) | 44 | 127 | 9 | 0 |
| c photo 200 dpi, 1 degree | 177 | 59 (33%) | 59 | 111 | 10 | 0 |
| d photo 250 dpi, 3 degrees | 177 | 56 (31%) | 56 | 117 | 6 | 0 |
| **all** | 708 | 208 (29%) | 208 | 479 | 31 | 0 |

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| pharmacy wholesaler | 84 | 14 (16%) | 14 | 70 | 0 | 0 |
| transporter | 32 | 13 (40%) | 13 | 18 | 1 | 0 |
| manufacturer's grid | 88 | 16 (18%) | 16 | 70 | 2 | 0 |
| thermal receipt | 64 | 27 (42%) | 27 | 37 | 0 | 0 |
| hosting invoice | 68 | 13 (19%) | 13 | 43 | 14 | 0 |
| rupees and paise apart | 80 | 44 (55%) | 44 | 33 | 3 | 0 |
| textile wholesaler | 80 | 16 (20%) | 16 | 63 | 1 | 0 |
| letter | 28 | 4 (14%) | 4 | 24 | 0 | 0 |
| commission agent | 56 | 16 (28%) | 16 | 40 | 0 | 0 |
| retail, prices with tax | 68 | 39 (57%) | 39 | 27 | 10 | 0 |
| printing press | 60 | 6 (10%) | 6 | 54 | 0 | 0 |
| **all** | 708 | 208 (29%) | 208 | 479 | 31 | 0 |

## The 31 bills as pictures, real `ocrs`

Pictures 7 to 9 are in another font, size, turn and light, and were not used for the work:

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| 7 fresh clean 250 dpi | 576 | 334 (57%) | 334 | 216 | 26 | 0 |
| 8 fresh photo 220 dpi | 576 | 337 (58%) | 337 | 220 | 19 | 0 |
| 9 fresh photo 170 dpi | 576 | 309 (53%) | 309 | 259 | 8 | 0 |
| **all** | 1728 | 980 (56%) | 980 | 695 | 53 | 0 |

Pictures 1 to 6 were:

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| 1 clean 300 dpi | 576 | 341 (59%) | 341 | 213 | 24 | 0 |
| 2 clean 200 dpi | 576 | 375 (65%) | 375 | 182 | 19 | 0 |
| 3 clean 150 dpi | 576 | 343 (59%) | 343 | 218 | 15 | 0 |
| 4 photo 300 dpi | 576 | 438 (76%) | 438 | 116 | 22 | 0 |
| 5 photo 200 dpi | 576 | 355 (61%) | 355 | 210 | 11 | 0 |
| 6 photo 150 dpi | 576 | 394 (68%) | 394 | 164 | 18 | 0 |
| **all** | 3456 | 2246 (64%) | 2246 | 1103 | 109 | 0 |

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| labels left | 156 | 111 (71%) | 111 | 40 | 5 | 0 |
| amounts right | 156 | 94 (60%) | 94 | 61 | 1 | 0 |
| two-column head | 504 | 370 (73%) | 370 | 101 | 33 | 0 |
| several rates | 450 | 346 (76%) | 346 | 84 | 20 | 0 |
| inter-State | 312 | 204 (65%) | 204 | 102 | 6 | 0 |
| bill of supply | 300 | 236 (78%) | 236 | 51 | 13 | 0 |
| service, SAC | 234 | 165 (70%) | 165 | 62 | 7 | 0 |
| discount, round-off | 378 | 223 (58%) | 223 | 150 | 5 | 0 |
| Hindi and English | 318 | 77 (24%) | 77 | 241 | 0 | 0 |
| multi-page | 648 | 420 (64%) | 420 | 211 | 19 | 0 |
| **all** | 3456 | 2246 (64%) | 2246 | 1103 | 109 | 0 |

**Time.** Release build, 4 processors, no graphics card: 0.9 to 1.7 seconds for the middle page of each
kind of picture, the longest 2.7.

**Hindi does not come through.** The models return Latin letters or question marks for Devanagari. A
label printed in English beside the Hindi is often still found; bilingual table headings mostly fail.

**What `ocrs` gets wrong most.** It returns the thousands comma as a full stop (`17.700.00`), drops the
decimal point (`85.50` as `8550`), loses a first digit, reads the rupee sign as a `3` or a `7`
(`₹1,800.00` as `31,800.00`), and reads `1` for `4`, `E` for `F` and `0` or `O` for `Q`. A comma is put
back where the figure can be no other (`17.700.00`, never `17.700`), only on text that waits for the
person; no digit is ever changed.

## The 31 bills as PDFs

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| labels left | 26 | 25 (96%) | 0 | 1 | 0 | 0 |
| amounts right | 26 | 25 (96%) | 3 | 1 | 0 | 0 |
| two-column head | 84 | 84 (100%) | 40 | 0 | 0 | 0 |
| several rates | 75 | 75 (100%) | 32 | 0 | 0 | 0 |
| inter-State | 52 | 52 (100%) | 19 | 0 | 0 | 0 |
| bill of supply | 50 | 49 (98%) | 23 | 1 | 0 | 0 |
| service, SAC | 39 | 39 (100%) | 19 | 0 | 0 | 0 |
| discount, round-off | 63 | 61 (96%) | 34 | 2 | 0 | 0 |
| Hindi and English | 53 | 52 (98%) | 30 | 1 | 0 | 0 |
| multi-page | 108 | 108 (100%) | 57 | 0 | 0 | 0 |
| **all** | 576 | 570 (98%) | 257 | 6 | 0 | 0 |

## How to run it

`cargo test -p ledgerly-assist --test s112_measured -- --nocapture --test-threads=1` prints the PDF tables.
`crates/ledgerly-assist/examples/bill_ocr.rs` says how the pictures are made and read.
