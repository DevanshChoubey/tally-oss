# Ledgerly 1.1.0

A large update to Ledgerly, the local-first, keyboard-driven desktop accounting app for Indian small
businesses. Your books stay in one company file on your computer. The full list of changes is in
[CHANGELOG.md](https://github.com/DevanshChoubey/tally-oss/blob/v1.1.0/CHANGELOG.md).

## Before you upgrade

- **Keep a copy of your company file.** Ledgerly makes a checked backup by itself before it upgrades
  a file, in a `Backups` folder beside it. After the upgrade, 1.0.2 and older cannot read the file.
  To go back, open that backup in the older version.
- **Some figures can change, in past periods too**, because mistakes in 1.0 are corrected. Compare
  what you have already filed or reported:
  - stock values, gross profit and the Balance Sheet, where customers returned goods, or where
    average cost, FIFO or last purchase cost is used across years;
  - Profit & Loss, where there are memorandum or reversing journal vouchers;
  - GSTR-3B, for late credit notes and late purchases, and for invoices saved before an item or a
    party was changed. Such an invoice is named: open it and save it again.
- **GSTR-3B asks for your filing frequency** (monthly or quarterly) before every part is worked out.

Read
[Check after upgrading](https://github.com/DevanshChoubey/tally-oss/blob/v1.1.0/CHANGELOG.md#check-after-upgrading)
for the whole list.

## What is new

- **Backups:** back up now or on a schedule, restore to a new file, encrypted company files, and
  users with security levels.
- **GST:** several GSTINs in one company, registrations that change on a date, reverse-charge
  documents, tax on advances, Rule 42, reversal and reclaim of input credit, GSTR-1 amendment
  tables, and GSTR-9 and CMP-08 workings.
- **e-Invoice and e-way bill:** JSON files for sales, credit and debit notes, self-invoices and
  delivery notes; the portal's answers are recorded from its response files.
- **TDS and TCS:** deduction on vouchers, challans, and the quarterly statement files.
- **Payroll:** attendance, pay heads, payslips, PF, ESI, professional tax and income tax on salary.
- **Stock:** several godowns, batches, stock journals, manufacturing, orders, delivery and receipt
  notes, price levels, physical stock, and a check for stock below zero.
- **Customers and suppliers:** credit limits, statements of account, payment reminders, balance
  confirmations, and dues to micro and small suppliers.
- **Reports:** Cash Flow, Funds Flow, Ratio Analysis, budgets, cost centres, group companies and
  more columns, saved as PDF, CSV or XLSX.
- **Entry:** saved vouchers and invoices can be altered, duplicated and inserted; foreign currencies;
  cheque printing.
- **Import and export:** spreadsheets, more of what an accounting file holds, and export of masters
  and vouchers as XML.

## Not in this release

- **The AI assistant.** It stays off. Nothing in this release contacts a network for AI.
- **Printing straight to a printer.** Save as PDF, then print from your PDF viewer.
- **GSTR-3B JSON export.** The working can be written as text; it is not a filing format.
- **Uploads to a portal.** Ledgerly writes the files; you upload them.
- **Checked by experts.** The Hindi wording has not been read by a native reviewer, and the returns
  have not been checked by a tax adviser. Look at each return before you file it.

What Ledgerly cannot work out, it refuses and says why. Smaller gaps are listed in
`design/PARITY-GAPS.md`.

## Installing (the installers are not signed)

The Windows and macOS packages are **not signed** with a developer certificate, so each system
warns you the first time. The warnings are expected; the steps below get past them. First check
the download (see "Check your download").

- **Windows** (`ledgerly-1.1.0-windows-x86_64-setup.exe` or the `.zip`): when SmartScreen says
  "Windows protected your PC", choose **More info**, then **Run anyway**.
- **macOS** (`ledgerly-1.1.0-macos-arm64.dmg`, Apple silicon): drag Ledgerly to Applications. The
  first time, right-click (or Control-click) the app and choose **Open**, then **Open** again. On
  macOS 15 and later that route may not offer Open: try to open the app once, then go to
  **System Settings > Privacy & Security**, scroll to the message about Ledgerly and choose
  **Open Anyway**.
- **Linux** (x86_64): `sudo apt install ./ledgerly_1.1.0_amd64.deb` (it installs `ledgerly-app`
  and `ledgerly`), or unpack `ledgerly-1.1.0-linux-x86_64.tar.gz` anywhere and run
  `ledgerly-app`. No signing warning applies.

## Check your download

Every file is listed in `SHA256SUMS.txt` on this release, and every file has signed build
provenance.

```bash
# in the folder with the files you downloaded and SHA256SUMS.txt
sha256sum --ignore-missing -c SHA256SUMS.txt          # Linux
shasum -a 256 --ignore-missing -c SHA256SUMS.txt      # macOS
# Windows (PowerShell): compare with the line for your file in SHA256SUMS.txt
Get-FileHash .\ledgerly-1.1.0-windows-x86_64-setup.exe -Algorithm SHA256

# build provenance (GitHub CLI): proves the file was built by this repository's release workflow
gh attestation verify ledgerly_1.1.0_amd64.deb --repo DevanshChoubey/tally-oss
```
