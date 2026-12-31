# The bill reader, measured (round s112, 2026-12-26; real photographs, round s113, and real PDFs, round s114, 2026-12-31)

What the reader takes from a supplier's bill, field by field, against values written by hand.

## Real photographs (round s113)

**A real phone photo is read far worse than any drawn bill. The reader is not fit to be relied on for
photos: about one main field in five is read, and almost no item.**

Twelve photographs of real suppliers' bills were set aside, labelled by hand before the reader ran, and
read once by the reader before round s113 and once after it. No rule was written from them, and the
reader was not changed after the second reading.

| Twelve real photos, real `ocrs`, as they were taken | Printed | Right before | Right after | Left out after | Wrong after, marked | Wrong after, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| supplier's name | 12 | 0 | 1 | 10 | 1 | 0 |
| supplier's GSTIN | 12 | 0 | 1 | 11 | 0 | 0 |
| invoice number | 10 | 1 | 2 | 7 | 1 | 0 |
| date | 11 | 2 | 4 | 7 | 0 | 0 |
| total | 7 | 1 | 3 | 4 | 0 | 0 |
| **the five main fields** | 52 | 4 (8%) | **11 (21%)** | 39 | 2 | **0** |
| amounts of item rows | 139 | 0 | **5 (4%)** | 134 | 0 | 0 |

Before, one value was wrong and marked. The two after are a supplier's name with the `For` of the
signature left on it, and an invoice number with an `L` read as `U`. One of the twelve, a tax invoice, is
still refused for a heading that says `Credit Note`.

- The photos come from a public set on Kaggle, "Indian Grocery Tax Invoice Image Dataset": 169 phone
  photos of the bills **one shop** received. Twelve bills of one shop's suppliers are a small and narrow
  sample. A shop in another trade or State may see better or worse.
- The bills show real names and numbers, so no photo, no text from one and no labels are in this
  repository. The tests of round s113 draw invented bills in the shapes that failed.
- Other photos of the same set were used to find the faults. Seven of those twelve lay on their side;
  all seven are now turned upright by the reader.
- Item tables fail mostly at their headings: `ocrs` loses letters, returns a line twice or runs headings
  together. It also drops decimal points; such a figure is left out unless the row's sum bears it out.
- A photo that does not read as a bill is read at up to four turns. With four read at once on 4
  processors a photo took 4 to 23 seconds.

Five published sample PDFs of a program not known to us, all one design, gave 54 of 68 values right, 14
left out and none wrong, before round s113.

## Real PDFs (round s114)

**The figures "after" are of bills the rules were then written from. They show that the faults were
fixed, not how a bill not seen before will be read. That needs other PDFs, and has not been measured.**

Thirty single bills were taken from PDFs that colleges had published, and from a
published set made by a program, and labelled by hand before the reader ran. The five main fields are the
supplier's name and GSTIN, the invoice number, the date and the total.

| Main fields | Printed | Right before | Right after | Left out after | Wrong after, marked | Wrong after, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| 4 PDFs from a billing program (3 suppliers) | 20 | 15 | **19** | 1 | 0 | **0** |
| 5 PDFs of the made-up set, one design | 20 | 15 | **18** | 2 | 0 | **0** |
| 21 scans, by the text the scanner hid in them | 105 | 28 | **30 (29%)** | 70 | 5 | **0** |
| the same 21 scans, as pictures, real `ocrs` | 105 | 30 | **33 (31%)** | 66 | 6 | **0** |

| Amounts of item rows | Printed | Right before | Right after | Wrong before | Wrong after |
|---|---:|---:|---:|---:|---:|
| 4 PDFs from a billing program | 3 | 3 | 3 | 3 | **0** |
| 5 PDFs of the made-up set | 19 | 0 | 0 | 0 | 0 |
| 21 scans, by their hidden text | 79 | 13 | 13 | 2 | 1 |
| the same 21 scans, as pictures | 79 | 2 | 2 | 2 | 1 |

- **A PDF from a billing program reads well at the top and the total. A scan does not:** about three main
  fields in ten, as with a photo.
- Three suppliers are far too few to say how the next supplier's PDF will do. Two of the four bills are
  the same bill, printed twice.
- What was wrong before: Tally's tax lines under the goods were read as goods; a rupee sign that the
  PDF's font does not name lost the total; `CGST - 0%` was no rate; a page mark was taken for the
  supplier; `proforma invoice` in a sentence refused a tax invoice.
- The item table of the made-up set (`Net Price`, `Net Worth`, `Gross Worth`) is still not read.
- The bills show real names and numbers, so no bill, no text from one and no labels are in this
  repository. The tests of round s114 draw invented bills in the shapes that failed.

## The honest figure for drawn bills

| | Printed | Read right | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|
| **PDFs in six designs never tuned for, by other tools, measured once** | 116 | **81 (69%)** | 35 | 0 | **0** |
| PDFs in ten layouts the reader was written for | 576 | 572 (99%) | 4 | 0 | 0 |
| Those bills as pictures not used for the work, real `ocrs` | 1,728 | 1,058 (61%) | 610 | 60 | 0 |
| Eleven designs, known by now, as pictures, real `ocrs` | 708 | 358 (50%) | 311 | 43 | 0 |

The first line is the one for a bill the reader has not met. It is six designs, and it is uneven: three
gave 95% or more, and the other three 78%, 35% and 19%. Of its 81 right values 52 wait for the person.
Zero wrong and not marked in 116 is a small sample, not a proof.

**It has not always been so.** Eleven earlier designs, each measured once on the reader of its day, gave
78 of 177 (44%), with 4 wrong and not marked in the first six: a table's column headed `From` taken for
the supplier's block, two item names cut in two, and a round-off of 0 rupees 40 paise read as 40 rupees.
The rule for keeping a confidence was changed after those (below). General rules were then written with
those eleven in view, so what they give now (140 of 177) is no measure.

The date rules were given 31 March 2027 as today's date, so that every drawn bill is in the past.

## What this is, and is not

- All bills from here on are **drawn by us, not real photographs or scans**; every company, GSTIN and figure is
  invented. The photo-like pictures are made from the drawings: turned by 0.6 to 3 degrees, blurred,
  unevenly lit, noisy, JPEG. They flatter the reader: see the real photographs above.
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

A date waits when its year has two digits, when day and month could change places and no other date on
the bill settles it (it is read day first), or when it is after today.

When the reader cannot tell how far a page leans it says so for that page: the amounts apart from their
labels and the item rows were not read. A table it cannot read has its rows counted, a row too many
rather than one passed over.

## What a person can let through

Values read by `ocrs` that are wrong and wait for a click, over 323 pictured bills (5,892 values):

| Kind | Count | Such as |
|---|---:|---|
| item name, supplier's name | 96 | `LED strip` as `IFD strip`, `Nilgiri` as `Nilairi` |
| unit | 60 | `Kg` as `Ka`, `Nos` as `NoS` |
| row figures | 29 | 40 as 10, 45.50 as 4550, `₹1,800` as 31,800 |
| invoice number | 20 | `VF-0093` as `VE-0093`, `TC/Q1/09` as `TC/01/09` |
| HSN | 5 | 4820 as 1820 |
| totals | 4 | 14,750.00 as 4,750.00; what the checks below could not judge |
| date, GSTIN, place of supply | 0 | misread ones do not parse, or fail the check character |
| **all** | 214 | |

**Nothing recomputes an invoice number, a date, a name, a unit or an HSN.** The engine compares the tax
and the totals only. A wrong invoice number also defeats the duplicate check and the match with
GSTR-2B. The screen must show the picture beside each value, and these above all.

What a sound rule can catch is refused, said, and never corrected: a GSTIN whose check character does not
fit; a taxable value, tax and total that do not agree; CGST and SGST that differ; heads that do not make
the total tax; a total or taxable value below one of its own rows; a quantity and rate that do not make
the amount; a place of supply in another State beside CGST; a date before 1 July 2017 on a bill with a
GSTIN; an invoice number rule 46(b) does not allow. A rule can judge only what was read: with one figure
missing the others pass.

## Six designs by other tools, never tuned for: PDFs

Drawn with `ReportLab` (five) and `LibreOffice` (one) after the reader was finished at commit cff5fbd32,
labelled by hand from `tests/fixtures/pdf/third.py`, measured once; the reader was not changed after it.

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| tile dealer | 20 | 20 (100%) | 11 | 0 | 0 | 0 |
| office supplies | 23 | 22 (95%) | 15 | 1 | 0 | 0 |
| lift maintenance | 13 | 13 (100%) | 9 | 0 | 0 | 0 |
| grocery distributor, fixed letters | 21 | 4 (19%) | 3 | 17 | 0 | 0 |
| printer supplies | 19 | 15 (78%) | 8 | 4 | 0 | 0 |
| chemicals (LibreOffice) | 20 | 7 (35%) | 6 | 13 | 0 | 0 |
| **all** | 116 | 81 (69%) | 52 | 35 | 0 | 0 |

Left out for want of: a label with its colon apart (`BILL NO  : KN8820`); a table in fixed letters set
close, whose words run together; `Name of Material` and `Net Qty` as headings; `Bill No. & Date` over
one value; a round-off with no sign. The rows were
counted and said in both tables. A label the reader does not know is passed over without a word: on the
bill in fixed letters nothing says that the taxable value, the tax and the round-off were not read, so
the screen must show each empty field.

## Eleven earlier designs: PDFs, as each was measured once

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

Read now, with rules written since, the first six give 80 of 104 and the five 60 of 73, none wrong. That
is no measure, since they had been seen.

## The eleven designs as pictures, real `ocrs`

Known by now, so a kind figure. Before the new rules it was 208 of 708 (29%).

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| a clean 200 dpi | 177 | 81 (45%) | 81 | 88 | 10 | 0 |
| b clean 300 dpi | 177 | 87 (49%) | 87 | 76 | 15 | 0 |
| c photo 200 dpi, 1 degree | 177 | 101 (57%) | 101 | 67 | 10 | 0 |
| d photo 250 dpi, 3 degrees | 177 | 89 (50%) | 89 | 80 | 8 | 0 |
| **all** | 708 | 358 (50%) | 358 | 311 | 43 | 0 |

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| pharmacy wholesaler | 84 | 29 (34%) | 29 | 55 | 0 | 0 |
| transporter | 32 | 22 (68%) | 22 | 9 | 1 | 0 |
| manufacturer's grid | 88 | 31 (35%) | 31 | 54 | 3 | 0 |
| thermal receipt | 64 | 28 (43%) | 28 | 36 | 0 | 0 |
| hosting invoice | 68 | 14 (20%) | 14 | 43 | 13 | 0 |
| rupees and paise apart | 80 | 52 (65%) | 52 | 25 | 3 | 0 |
| textile wholesaler | 80 | 56 (70%) | 56 | 17 | 7 | 0 |
| letter | 28 | 9 (32%) | 9 | 19 | 0 | 0 |
| commission agent | 56 | 37 (66%) | 37 | 18 | 3 | 0 |
| retail, prices with tax | 68 | 44 (64%) | 44 | 22 | 2 | 0 |
| printing press | 60 | 36 (60%) | 36 | 13 | 11 | 0 |
| **all** | 708 | 358 (50%) | 358 | 311 | 43 | 0 |

## The 31 bills as pictures, real `ocrs`

Read again once with the lean of each line, which `ocrs` knows and the reader now uses. The lean itself
gave 35 more right values on pictures 1 to 6, 24 more on 7 to 9 and none on the designs; no page is now
left out for its lean (13 were). The other gains are the new rules'.

Pictures 7 to 9 are in another font, size, turn and light, and were not used for the work:

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| 7 fresh clean 250 dpi | 576 | 371 (64%) | 371 | 173 | 32 | 0 |
| 8 fresh photo 220 dpi | 576 | 361 (62%) | 361 | 196 | 19 | 0 |
| 9 fresh photo 170 dpi | 576 | 326 (56%) | 326 | 241 | 9 | 0 |
| **all** | 1728 | 1058 (61%) | 1058 | 610 | 60 | 0 |

Pictures 1 to 6 were:

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| 1 clean 300 dpi | 576 | 349 (60%) | 349 | 204 | 25 | 0 |
| 2 clean 200 dpi | 576 | 413 (71%) | 413 | 143 | 20 | 0 |
| 3 clean 150 dpi | 576 | 347 (60%) | 347 | 214 | 15 | 0 |
| 4 photo 300 dpi | 576 | 449 (77%) | 449 | 105 | 22 | 0 |
| 5 photo 200 dpi | 576 | 367 (63%) | 367 | 198 | 11 | 0 |
| 6 photo 150 dpi | 576 | 413 (71%) | 413 | 145 | 18 | 0 |
| **all** | 3456 | 2338 (67%) | 2338 | 1009 | 111 | 0 |

| | Printed | Read right | of these, to confirm | Left out | Wrong, marked | Wrong, NOT marked |
|---|---:|---:|---:|---:|---:|---:|
| labels left | 156 | 117 (75%) | 117 | 34 | 5 | 0 |
| amounts right | 156 | 129 (82%) | 129 | 26 | 1 | 0 |
| two-column head | 504 | 373 (74%) | 373 | 98 | 33 | 0 |
| several rates | 450 | 346 (76%) | 346 | 84 | 20 | 0 |
| inter-State | 312 | 204 (65%) | 204 | 102 | 6 | 0 |
| bill of supply | 300 | 236 (78%) | 236 | 51 | 13 | 0 |
| service, SAC | 234 | 174 (74%) | 174 | 53 | 7 | 0 |
| discount, round-off | 378 | 224 (59%) | 224 | 149 | 5 | 0 |
| Hindi and English | 318 | 94 (29%) | 94 | 223 | 1 | 0 |
| multi-page | 648 | 441 (68%) | 441 | 189 | 20 | 0 |
| **all** | 3456 | 2338 (67%) | 2338 | 1009 | 111 | 0 |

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
| labels left | 26 | 26 (100%) | 2 | 0 | 0 | 0 |
| amounts right | 26 | 25 (96%) | 4 | 1 | 0 | 0 |
| two-column head | 84 | 84 (100%) | 40 | 0 | 0 | 0 |
| several rates | 75 | 75 (100%) | 33 | 0 | 0 | 0 |
| inter-State | 52 | 52 (100%) | 21 | 0 | 0 | 0 |
| bill of supply | 50 | 49 (98%) | 26 | 1 | 0 | 0 |
| service, SAC | 39 | 39 (100%) | 19 | 0 | 0 | 0 |
| discount, round-off | 63 | 61 (96%) | 35 | 2 | 0 | 0 |
| Hindi and English | 53 | 53 (100%) | 31 | 0 | 0 | 0 |
| multi-page | 108 | 108 (100%) | 59 | 0 | 0 | 0 |
| **all** | 576 | 572 (99%) | 270 | 4 | 0 | 0 |

## After round s113

The tables above are of round s112. The rules of round s113 were written with real photos in view, not
these bills. The PDFs in ten layouts read as before (572 of 576, none wrong). The six designs by other
tools give 90 of 116 and none wrong, no measure any more. The pictures were not read again.

## After round s114

The PDFs in ten layouts read as before (572 of 576, none wrong). The six designs by other tools give 91 of
116 and none wrong. The pictures were not read again.

## How to run it

`cargo test -p ledgerly-assist --test s112_measured -- --nocapture --test-threads=1` prints the PDF tables.
`crates/ledgerly-assist/examples/bill_ocr.rs` says how the pictures are made and read.
