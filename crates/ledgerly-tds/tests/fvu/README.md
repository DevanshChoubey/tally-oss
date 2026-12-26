# Statement files the engine wrote, and what the File Validation Utility answered

Provenance: `observed`. Protean's TDS/TCS File Validation Utility (FVU), version 9.5 for 2023-24 to
2025-26 and 1.2 for 2026-27, downloaded from
<https://tinpan.proteantech.in/downloads/e-tds/eTDS-download-regular.html>, was run offline on
2026-12-26 on the files that `ledgerly-api/tests/s111_fvu_files.rs`, `s111_fvu_form_138.rs` and
`ledgerly-tds/tests/s111_fvu_writer.rs` write. The first two take whole quarters through the engine;
the third lays out rows by the writer alone (each section code, and rows to non-residents).

"Accepted" means that the utility wrote its output file (`out.fvu.uenc`) and no error report.

**The files here are not byte for byte the files that were run.** The utility refuses an invented TAN
(T-FV-1010), Accounts Office number (T-FV-2226) and Form 24G receipt number (T-FV-3149). The run had
numbers it takes in those fields; here they are invented (file header 8 and batch header 13; batch
header 68; challan field 16, or 15 under the 2025 Act). A script compared each pair on 2026-12-26:
every other field is the same. Line ends are LF here and were CR LF in the run. All other data is
invented too.

A statement with a bank challan needs the department's challan (`.csi`) file, which comes only from a
portal sign-in. The utility answers T-FV-1041 without it, so an ordinary company's file with a bank
challan was **not** passed end to end. It still named errors in the challan and batch header of such a
file (second table), but not one in a row under the challan.

| File | Utility | Answer |
|---|---|---|
| `138-2026-book-entry.txt` | 1.2 | accepted |
| `138-2026-challan.txt` | 1.2 | T-FV-1041 only |
| `140-2026-book-entry.txt` | 1.2 | accepted |
| `140-2026-challan.txt` | 1.2 | T-FV-1041 only |
| `140-2026-codes.txt` | 1.2 | accepted |
| `140-2026-nil.txt` | 1.2 | accepted |
| `143-2026-book-entry.txt` | 1.2 | accepted |
| `143-2026-challan.txt` | 1.2 | T-FV-1041 only |
| `143-2026-codes.txt` | 1.2 | accepted |
| `143-2026-nil.txt` | 1.2 | accepted |
| `144-2026-act-rate.txt` | 1.2 | accepted |
| `144-2026-whole-rate.txt` | 1.2 | accepted |
| `26q-2023-book-entry.txt` | 9.5 | accepted |
| `26q-2023-nil.txt` | 9.5 | accepted |
| `26q-2024-book-entry.txt` | 9.5 | accepted |
| `26q-2024-nil.txt` | 9.5 | accepted |
| `26q-2025-book-entry.txt` | 9.5 | accepted |
| `26q-2025-challan.txt` | 9.5 | T-FV-1041 only |
| `26q-2025-codes.txt` | 9.5 | accepted |
| `26q-2025-nil.txt` | 9.5 | accepted |
| `27eq-2023-book-entry.txt` | 9.5 | accepted |
| `27eq-2023-nil.txt` | 9.5 | accepted |
| `27eq-2024-book-entry.txt` | 9.5 | accepted |
| `27eq-2024-nil.txt` | 9.5 | accepted |
| `27eq-2025-book-entry.txt` | 9.5 | accepted |
| `27eq-2025-challan.txt` | 9.5 | T-FV-1041 only |
| `27eq-2025-codes.txt` | 9.5 | accepted |
| `27eq-2025-nil.txt` | 9.5 | accepted |
| `27q-2025-act-rate.txt` | 9.5 | accepted |
| `27q-2025-whole-rate.txt` | 9.5 | accepted |

## Fields changed on purpose

One field of an accepted file changed at a time, run on 2026-12-25 with the same two versions, to see
that the utility reads it:

| File | Change | Utility | Answer |
|---|---|---|---|
| `138-2026-book-entry` | record 2 field 49 = (empty) | 1.2 | T-FV-2127 Invalid count of salary detail record; T_FV_6381 At least one deductee/collectee record is required in TDS/TCS statement as per Income Tax Department guidelines. Please add deductee/collectee details before validating the statement. |
| `26q-2025-book-entry` | record 4 field 8 = 02 | 9.5 | T-FV-4056 Invalid value in the field Deductee/Collectee Code or value not as per file format |
| `26q-2025-book-entry` | record 4 field 12 = 10 | 9.5 | T_FV_4325 Incorrect employee reference number/deductee reference number provided. Please provide valid employee reference number/deductee reference number. |
| `26q-2025-book-entry` | record 4 field 12 = (empty) | 9.5 | valid |
| `27eq-2025-book-entry` | record 4 field 31 = N | 9.5 | T-FV-4339 No value to be provided under this field. |
| `27eq-2025-book-entry` | record 4 field 31 = Y, record 4 field 32 = N | 9.5 | T-FV-4339 No value to be provided under this field. |
| `27eq-2025-book-entry` | record 8 field 31 = (empty) | 9.5 | T-FV-4351 Invalid value. Allowed values are Y or N (in capital). |
| `26q-2025-nil` | record 6 field 33 = 94Q | 9.5 | T_FV_6210 Invalid Remark Value provided for Section 194Q. Remarks 'C', 'S', 'A' and 'U' are applicable for this section |
| `140-2026-nil` | record 6 field 15 = 1028 | 1.2 | T_FV_6446 Invalid Remark for selected section code of Form 140. |
| `140-2026-nil` | record 6 field 15 = 1008 | 1.2 | T_FV_6446 Invalid Remark for selected section code of Form 140. |
| `140-2026-nil` | record 6 field 15 = 1009 | 1.2 | T_FV_6446 Invalid Remark for selected section code of Form 140. |
| `26q-2025-challan` | record 4 field 8 = 02 | 9.5 | T-FV-1041 Challan Input File (CSI File) is Mandatory for verification of Non-nil Challans in the TDS/TCS statements |
| `26q-2025-challan` | record 3 field 40 = 999 | 9.5 | T-FV-1041 Challan Input File (CSI File) is Mandatory for verification of Non-nil Challans in the TDS/TCS statements; T-FV-3159 The entered Minor Head code is invalid. |
| `26q-2025-challan` | record 3 field 16 = 123 | 9.5 | T-FV-1041 Challan Input File (CSI File) is Mandatory for verification of Non-nil Challans in the TDS/TCS statements; T-FV-3035 Invalid value under field 'Bank Branch Code' / 'Form 24G' receipt number. |
| `26q-2025-challan` | record 2 field 26 = 99 | 9.5 | T-FV-2041 Invalid Employer's / Deductor's / Collector's Address - State; T_FV_6381 At least one deductee/collectee record is required in TDS/TCS statement as per Income Tax Department guidelines. Please add deductee/collectee details before validating the statement. |
| `26q-2025-codes` | record 4 field 26 = 5.0000 | 9.5 | T-FV-4278 Invalid tax deducted amount.Enter valid tax deducted amount. |
| `27q-2025-act-rate` | record 4 field 26 = 5.0000 | 9.5 | valid |
| `27q-2025-act-rate` | record 4 field 26 = 45.0000 | 9.5 | T-FV-4278 Invalid tax deducted amount.Enter valid tax deducted amount. |

## To run it again

Set `LEDGERLY_FVU_OUT` to a folder and run the three tests: they write the files there and compare
nothing. `LEDGERLY_FVU_NUMBERS` takes the TAN, Accounts Office number and receipt number to write,
parted by spaces. A file whose layout changes has to be accepted again before it replaces one here.
