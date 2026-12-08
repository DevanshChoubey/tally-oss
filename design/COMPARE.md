# App against mock

100 app captures are paired with a mock capture of the same theme and state id. SSIM is 1 for identical images; lower is a bigger difference, and the list runs worst first.

| Theme | State | SSIM |
| --- | --- | --- |
| dark | balance-sheet.monthly | 0.5170 |
| dark | bank.ai-suggestions | 0.5865 |
| dark | ai.review.default | 0.5904 |
| dark | bank.default | 0.5962 |
| dark | bank.offline-ai | 0.5962 |
| dark | ai.purchase-bill.needs-review | 0.5965 |
| dark | audit.default | 0.5991 |
| dark | backup.upgraded | 0.6143 |
| dark | backup.restore-refused | 0.6152 |
| dark | bank.rules | 0.6192 |
| dark | ai.ai-settings.local-downloading | 0.6219 |
| dark | ai.ai-settings.local-ready | 0.6233 |
| dark | ai.purchase-bill.ledger-lines | 0.6254 |
| dark | bank.create-voucher | 0.6284 |
| dark | backup.restore | 0.6293 |
| dark | backup.restored | 0.6295 |
| dark | ai.quick-entry.proposal | 0.6298 |
| dark | balance-sheet.provisional | 0.6302 |
| dark | bank.rule-voucher | 0.6306 |
| dark | ai.quick-entry.rejected | 0.6332 |
| dark | ai.ai-settings.local | 0.6341 |
| dark | ai.ai-settings.cloud | 0.6354 |
| dark | backup.updates-file-matches | 0.6357 |
| dark | ai.ai-settings.local-download-failed | 0.6372 |
| dark | backup.restore-encrypted | 0.6397 |
| dark | backup.updates-file-differs | 0.6417 |
| dark | ai.ai-settings.cloud-edit | 0.6455 |
| dark | backup.backed-up | 0.6478 |
| dark | ai.ask.result | 0.6512 |
| dark | backup.default | 0.6519 |
| dark | bank.brs-exported | 0.6523 |
| dark | balance-sheet.voucher-irn-recorded | 0.6540 |
| dark | balance-sheet.ledger-daily | 0.6547 |
| dark | balance-sheet.ledger-daily-highlow | 0.6547 |
| dark | balance-sheet.voucher-irn-mismatch | 0.6548 |
| dark | balance-sheet.voucher-ewb-cancel | 0.6595 |
| dark | balance-sheet.detailed | 0.6602 |
| dark | ai.purchase-bill.reading | 0.6610 |
| dark | balance-sheet.voucher-irn-type | 0.6617 |
| dark | backup.updates-available | 0.6629 |
| dark | balance-sheet.ledger-daily-configure | 0.6643 |
| dark | backup.weekly-days | 0.6657 |
| dark | backup.monthly-dates | 0.6671 |
| dark | balance-sheet.voucher-irn-cancel | 0.6674 |
| dark | balance-sheet.voucher-ewb-extend | 0.6694 |
| dark | ai.quick-entry.unknown-ledger | 0.6696 |
| dark | balance-sheet.voucher-ewb-partb | 0.6723 |
| dark | bank.brs | 0.6751 |
| dark | balance-sheet.voucher-irn-refused | 0.6768 |
| dark | balance-sheet.voucher-einvoice-exported | 0.6776 |
| dark | ai.quick-entry.accepted | 0.6814 |
| dark | balance-sheet.auto-column | 0.6862 |
| dark | balance-sheet.voucher-price-level | 0.6863 |
| dark | balance-sheet.voucher-irn-cancelled | 0.6876 |
| dark | balance-sheet.voucher | 0.7014 |
| dark | balance-sheet.default | 0.7170 |
| dark | balance-sheet.group-monthly | 0.7187 |
| dark | balance-sheet.voucher-audit-loading | 0.7216 |
| dark | balance-sheet.ledger-monthly | 0.7248 |
| dark | balance-sheet.loading | 0.7250 |
| dark | ai.purchase-bill.cloud-send | 0.7255 |
| dark | balance-sheet.ledger-monthly-auto-column | 0.7288 |
| dark | balance-sheet.voucher-preclose | 0.7314 |
| dark | ai.purchase-bill.cloud-reading | 0.7359 |
| dark | balance-sheet.ledger | 0.7390 |
| dark | balance-sheet.group | 0.7414 |
| dark | balance-sheet.group-auto-column | 0.7423 |
| dark | audit.loading | 0.7511 |
| dark | balance-sheet.voucher-preclosed | 0.7551 |
| dark | ai.ask.unsupported | 0.7631 |
| dark | ai.purchase-bill.rejected | 0.7644 |
| dark | ai.purchase-bill.cloud-declined | 0.7665 |
| dark | ai.quick-entry.not-installed | 0.7676 |
| dark | ai.ask.failed | 0.7765 |
| dark | balance-sheet.ledger-quarterly-configure | 0.7779 |
| dark | ai.quick-entry.read-failed | 0.7810 |
| dark | ai.quick-entry.loading | 0.7821 |
| dark | ai.ask.idle | 0.7831 |
| dark | balance-sheet.ledger-quarterly-total | 0.7838 |
| dark | balance-sheet.ledger-quarterly | 0.7852 |
| dark | backup.updates-failed | 0.7853 |
| dark | audit.integrity | 0.7927 |
| dark | ai.quick-entry.idle | 0.7964 |
| dark | batch-summary.default | 0.8012 |
| dark | ask.gate-reading | 0.8016 |
| dark | backup.updates-none | 0.8027 |
| dark | bank.import-error | 0.8035 |
| dark | audit.unsupported | 0.8121 |
| dark | backup.updates-reduced-motion | 0.8132 |
| dark | ai.home.loading-unnamed | 0.8132 |
| dark | backup.updates-off | 0.8136 |
| dark | backup.loading | 0.8154 |
| dark | bank.empty | 0.8154 |
| dark | ai.purchase-bill.choose | 0.8302 |
| dark | ai.purchase-bill.error | 0.8415 |
| dark | bank-chooser.default | 0.8513 |
| dark | ai-settings.off | 0.8663 |
| dark | bills-pending.purchase | 0.8697 |
| dark | bills-pending.sales | 0.8709 |
| dark | bom.default | not scored |

## dark / balance-sheet.monthly

SSIM 0.5170

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.monthly.webp" width="480" alt="mock dark balance-sheet.monthly"></td>
<td><img src="app-captures/dark/balance-sheet.monthly.webp" width="480" alt="app dark balance-sheet.monthly"></td>
</tr>
</table>

## dark / bank.ai-suggestions

SSIM 0.5865

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.ai-suggestions.webp" width="480" alt="mock dark bank.ai-suggestions"></td>
<td><img src="app-captures/dark/bank.ai-suggestions.webp" width="480" alt="app dark bank.ai-suggestions"></td>
</tr>
</table>

## dark / ai.review.default

SSIM 0.5904

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.review.default.webp" width="480" alt="mock dark ai.review.default"></td>
<td><img src="app-captures/dark/ai.review.default.webp" width="480" alt="app dark ai.review.default"></td>
</tr>
</table>

## dark / bank.default

SSIM 0.5962

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.default.webp" width="480" alt="mock dark bank.default"></td>
<td><img src="app-captures/dark/bank.default.webp" width="480" alt="app dark bank.default"></td>
</tr>
</table>

## dark / bank.offline-ai

SSIM 0.5962

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.offline-ai.webp" width="480" alt="mock dark bank.offline-ai"></td>
<td><img src="app-captures/dark/bank.offline-ai.webp" width="480" alt="app dark bank.offline-ai"></td>
</tr>
</table>

## dark / ai.purchase-bill.needs-review

SSIM 0.5965

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.purchase-bill.needs-review.webp" width="480" alt="mock dark ai.purchase-bill.needs-review"></td>
<td><img src="app-captures/dark/ai.purchase-bill.needs-review.webp" width="480" alt="app dark ai.purchase-bill.needs-review"></td>
</tr>
</table>

## dark / audit.default

SSIM 0.5991

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/audit.default.webp" width="480" alt="mock dark audit.default"></td>
<td><img src="app-captures/dark/audit.default.webp" width="480" alt="app dark audit.default"></td>
</tr>
</table>

## dark / backup.upgraded

SSIM 0.6143

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.upgraded.webp" width="480" alt="mock dark backup.upgraded"></td>
<td><img src="app-captures/dark/backup.upgraded.webp" width="480" alt="app dark backup.upgraded"></td>
</tr>
</table>

## dark / backup.restore-refused

SSIM 0.6152

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.restore-refused.webp" width="480" alt="mock dark backup.restore-refused"></td>
<td><img src="app-captures/dark/backup.restore-refused.webp" width="480" alt="app dark backup.restore-refused"></td>
</tr>
</table>

## dark / bank.rules

SSIM 0.6192

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.rules.webp" width="480" alt="mock dark bank.rules"></td>
<td><img src="app-captures/dark/bank.rules.webp" width="480" alt="app dark bank.rules"></td>
</tr>
</table>

## dark / ai.ai-settings.local-downloading

SSIM 0.6219

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.ai-settings.local-downloading.webp" width="480" alt="mock dark ai.ai-settings.local-downloading"></td>
<td><img src="app-captures/dark/ai.ai-settings.local-downloading.webp" width="480" alt="app dark ai.ai-settings.local-downloading"></td>
</tr>
</table>

## dark / ai.ai-settings.local-ready

SSIM 0.6233

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.ai-settings.local-ready.webp" width="480" alt="mock dark ai.ai-settings.local-ready"></td>
<td><img src="app-captures/dark/ai.ai-settings.local-ready.webp" width="480" alt="app dark ai.ai-settings.local-ready"></td>
</tr>
</table>

## dark / ai.purchase-bill.ledger-lines

SSIM 0.6254

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.purchase-bill.ledger-lines.webp" width="480" alt="mock dark ai.purchase-bill.ledger-lines"></td>
<td><img src="app-captures/dark/ai.purchase-bill.ledger-lines.webp" width="480" alt="app dark ai.purchase-bill.ledger-lines"></td>
</tr>
</table>

## dark / bank.create-voucher

SSIM 0.6284

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.create-voucher.webp" width="480" alt="mock dark bank.create-voucher"></td>
<td><img src="app-captures/dark/bank.create-voucher.webp" width="480" alt="app dark bank.create-voucher"></td>
</tr>
</table>

## dark / backup.restore

SSIM 0.6293

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.restore.webp" width="480" alt="mock dark backup.restore"></td>
<td><img src="app-captures/dark/backup.restore.webp" width="480" alt="app dark backup.restore"></td>
</tr>
</table>

## dark / backup.restored

SSIM 0.6295

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.restored.webp" width="480" alt="mock dark backup.restored"></td>
<td><img src="app-captures/dark/backup.restored.webp" width="480" alt="app dark backup.restored"></td>
</tr>
</table>

## dark / ai.quick-entry.proposal

SSIM 0.6298

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.quick-entry.proposal.webp" width="480" alt="mock dark ai.quick-entry.proposal"></td>
<td><img src="app-captures/dark/ai.quick-entry.proposal.webp" width="480" alt="app dark ai.quick-entry.proposal"></td>
</tr>
</table>

## dark / balance-sheet.provisional

SSIM 0.6302

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.provisional.webp" width="480" alt="mock dark balance-sheet.provisional"></td>
<td><img src="app-captures/dark/balance-sheet.provisional.webp" width="480" alt="app dark balance-sheet.provisional"></td>
</tr>
</table>

## dark / bank.rule-voucher

SSIM 0.6306

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.rule-voucher.webp" width="480" alt="mock dark bank.rule-voucher"></td>
<td><img src="app-captures/dark/bank.rule-voucher.webp" width="480" alt="app dark bank.rule-voucher"></td>
</tr>
</table>

## dark / ai.quick-entry.rejected

SSIM 0.6332

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.quick-entry.rejected.webp" width="480" alt="mock dark ai.quick-entry.rejected"></td>
<td><img src="app-captures/dark/ai.quick-entry.rejected.webp" width="480" alt="app dark ai.quick-entry.rejected"></td>
</tr>
</table>

## dark / ai.ai-settings.local

SSIM 0.6341

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.ai-settings.local.webp" width="480" alt="mock dark ai.ai-settings.local"></td>
<td><img src="app-captures/dark/ai.ai-settings.local.webp" width="480" alt="app dark ai.ai-settings.local"></td>
</tr>
</table>

## dark / ai.ai-settings.cloud

SSIM 0.6354

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.ai-settings.cloud.webp" width="480" alt="mock dark ai.ai-settings.cloud"></td>
<td><img src="app-captures/dark/ai.ai-settings.cloud.webp" width="480" alt="app dark ai.ai-settings.cloud"></td>
</tr>
</table>

## dark / backup.updates-file-matches

SSIM 0.6357

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.updates-file-matches.webp" width="480" alt="mock dark backup.updates-file-matches"></td>
<td><img src="app-captures/dark/backup.updates-file-matches.webp" width="480" alt="app dark backup.updates-file-matches"></td>
</tr>
</table>

## dark / ai.ai-settings.local-download-failed

SSIM 0.6372

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.ai-settings.local-download-failed.webp" width="480" alt="mock dark ai.ai-settings.local-download-failed"></td>
<td><img src="app-captures/dark/ai.ai-settings.local-download-failed.webp" width="480" alt="app dark ai.ai-settings.local-download-failed"></td>
</tr>
</table>

## dark / backup.restore-encrypted

SSIM 0.6397

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.restore-encrypted.webp" width="480" alt="mock dark backup.restore-encrypted"></td>
<td><img src="app-captures/dark/backup.restore-encrypted.webp" width="480" alt="app dark backup.restore-encrypted"></td>
</tr>
</table>

## dark / backup.updates-file-differs

SSIM 0.6417

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.updates-file-differs.webp" width="480" alt="mock dark backup.updates-file-differs"></td>
<td><img src="app-captures/dark/backup.updates-file-differs.webp" width="480" alt="app dark backup.updates-file-differs"></td>
</tr>
</table>

## dark / ai.ai-settings.cloud-edit

SSIM 0.6455

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.ai-settings.cloud-edit.webp" width="480" alt="mock dark ai.ai-settings.cloud-edit"></td>
<td><img src="app-captures/dark/ai.ai-settings.cloud-edit.webp" width="480" alt="app dark ai.ai-settings.cloud-edit"></td>
</tr>
</table>

## dark / backup.backed-up

SSIM 0.6478

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.backed-up.webp" width="480" alt="mock dark backup.backed-up"></td>
<td><img src="app-captures/dark/backup.backed-up.webp" width="480" alt="app dark backup.backed-up"></td>
</tr>
</table>

## dark / ai.ask.result

SSIM 0.6512

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.ask.result.webp" width="480" alt="mock dark ai.ask.result"></td>
<td><img src="app-captures/dark/ai.ask.result.webp" width="480" alt="app dark ai.ask.result"></td>
</tr>
</table>

## dark / backup.default

SSIM 0.6519

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.default.webp" width="480" alt="mock dark backup.default"></td>
<td><img src="app-captures/dark/backup.default.webp" width="480" alt="app dark backup.default"></td>
</tr>
</table>

## dark / bank.brs-exported

SSIM 0.6523

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.brs-exported.webp" width="480" alt="mock dark bank.brs-exported"></td>
<td><img src="app-captures/dark/bank.brs-exported.webp" width="480" alt="app dark bank.brs-exported"></td>
</tr>
</table>

## dark / balance-sheet.voucher-irn-recorded

SSIM 0.6540

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-irn-recorded.webp" width="480" alt="mock dark balance-sheet.voucher-irn-recorded"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-irn-recorded.webp" width="480" alt="app dark balance-sheet.voucher-irn-recorded"></td>
</tr>
</table>

## dark / balance-sheet.ledger-daily

SSIM 0.6547

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-daily.webp" width="480" alt="mock dark balance-sheet.ledger-daily"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-daily.webp" width="480" alt="app dark balance-sheet.ledger-daily"></td>
</tr>
</table>

## dark / balance-sheet.ledger-daily-highlow

SSIM 0.6547

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-daily-highlow.webp" width="480" alt="mock dark balance-sheet.ledger-daily-highlow"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-daily-highlow.webp" width="480" alt="app dark balance-sheet.ledger-daily-highlow"></td>
</tr>
</table>

## dark / balance-sheet.voucher-irn-mismatch

SSIM 0.6548

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-irn-mismatch.webp" width="480" alt="mock dark balance-sheet.voucher-irn-mismatch"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-irn-mismatch.webp" width="480" alt="app dark balance-sheet.voucher-irn-mismatch"></td>
</tr>
</table>

## dark / balance-sheet.voucher-ewb-cancel

SSIM 0.6595

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-ewb-cancel.webp" width="480" alt="mock dark balance-sheet.voucher-ewb-cancel"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-ewb-cancel.webp" width="480" alt="app dark balance-sheet.voucher-ewb-cancel"></td>
</tr>
</table>

## dark / balance-sheet.detailed

SSIM 0.6602

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.detailed.webp" width="480" alt="mock dark balance-sheet.detailed"></td>
<td><img src="app-captures/dark/balance-sheet.detailed.webp" width="480" alt="app dark balance-sheet.detailed"></td>
</tr>
</table>

## dark / ai.purchase-bill.reading

SSIM 0.6610

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.purchase-bill.reading.webp" width="480" alt="mock dark ai.purchase-bill.reading"></td>
<td><img src="app-captures/dark/ai.purchase-bill.reading.webp" width="480" alt="app dark ai.purchase-bill.reading"></td>
</tr>
</table>

## dark / balance-sheet.voucher-irn-type

SSIM 0.6617

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-irn-type.webp" width="480" alt="mock dark balance-sheet.voucher-irn-type"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-irn-type.webp" width="480" alt="app dark balance-sheet.voucher-irn-type"></td>
</tr>
</table>

## dark / backup.updates-available

SSIM 0.6629

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.updates-available.webp" width="480" alt="mock dark backup.updates-available"></td>
<td><img src="app-captures/dark/backup.updates-available.webp" width="480" alt="app dark backup.updates-available"></td>
</tr>
</table>

## dark / balance-sheet.ledger-daily-configure

SSIM 0.6643

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-daily-configure.webp" width="480" alt="mock dark balance-sheet.ledger-daily-configure"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-daily-configure.webp" width="480" alt="app dark balance-sheet.ledger-daily-configure"></td>
</tr>
</table>

## dark / backup.weekly-days

SSIM 0.6657

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.weekly-days.webp" width="480" alt="mock dark backup.weekly-days"></td>
<td><img src="app-captures/dark/backup.weekly-days.webp" width="480" alt="app dark backup.weekly-days"></td>
</tr>
</table>

## dark / backup.monthly-dates

SSIM 0.6671

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.monthly-dates.webp" width="480" alt="mock dark backup.monthly-dates"></td>
<td><img src="app-captures/dark/backup.monthly-dates.webp" width="480" alt="app dark backup.monthly-dates"></td>
</tr>
</table>

## dark / balance-sheet.voucher-irn-cancel

SSIM 0.6674

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-irn-cancel.webp" width="480" alt="mock dark balance-sheet.voucher-irn-cancel"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-irn-cancel.webp" width="480" alt="app dark balance-sheet.voucher-irn-cancel"></td>
</tr>
</table>

## dark / balance-sheet.voucher-ewb-extend

SSIM 0.6694

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-ewb-extend.webp" width="480" alt="mock dark balance-sheet.voucher-ewb-extend"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-ewb-extend.webp" width="480" alt="app dark balance-sheet.voucher-ewb-extend"></td>
</tr>
</table>

## dark / ai.quick-entry.unknown-ledger

SSIM 0.6696

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.quick-entry.unknown-ledger.webp" width="480" alt="mock dark ai.quick-entry.unknown-ledger"></td>
<td><img src="app-captures/dark/ai.quick-entry.unknown-ledger.webp" width="480" alt="app dark ai.quick-entry.unknown-ledger"></td>
</tr>
</table>

## dark / balance-sheet.voucher-ewb-partb

SSIM 0.6723

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-ewb-partb.webp" width="480" alt="mock dark balance-sheet.voucher-ewb-partb"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-ewb-partb.webp" width="480" alt="app dark balance-sheet.voucher-ewb-partb"></td>
</tr>
</table>

## dark / bank.brs

SSIM 0.6751

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.brs.webp" width="480" alt="mock dark bank.brs"></td>
<td><img src="app-captures/dark/bank.brs.webp" width="480" alt="app dark bank.brs"></td>
</tr>
</table>

## dark / balance-sheet.voucher-irn-refused

SSIM 0.6768

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-irn-refused.webp" width="480" alt="mock dark balance-sheet.voucher-irn-refused"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-irn-refused.webp" width="480" alt="app dark balance-sheet.voucher-irn-refused"></td>
</tr>
</table>

## dark / balance-sheet.voucher-einvoice-exported

SSIM 0.6776

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-einvoice-exported.webp" width="480" alt="mock dark balance-sheet.voucher-einvoice-exported"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-einvoice-exported.webp" width="480" alt="app dark balance-sheet.voucher-einvoice-exported"></td>
</tr>
</table>

## dark / ai.quick-entry.accepted

SSIM 0.6814

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.quick-entry.accepted.webp" width="480" alt="mock dark ai.quick-entry.accepted"></td>
<td><img src="app-captures/dark/ai.quick-entry.accepted.webp" width="480" alt="app dark ai.quick-entry.accepted"></td>
</tr>
</table>

## dark / balance-sheet.auto-column

SSIM 0.6862

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.auto-column.webp" width="480" alt="mock dark balance-sheet.auto-column"></td>
<td><img src="app-captures/dark/balance-sheet.auto-column.webp" width="480" alt="app dark balance-sheet.auto-column"></td>
</tr>
</table>

## dark / balance-sheet.voucher-price-level

SSIM 0.6863

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-price-level.webp" width="480" alt="mock dark balance-sheet.voucher-price-level"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-price-level.webp" width="480" alt="app dark balance-sheet.voucher-price-level"></td>
</tr>
</table>

## dark / balance-sheet.voucher-irn-cancelled

SSIM 0.6876

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-irn-cancelled.webp" width="480" alt="mock dark balance-sheet.voucher-irn-cancelled"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-irn-cancelled.webp" width="480" alt="app dark balance-sheet.voucher-irn-cancelled"></td>
</tr>
</table>

## dark / balance-sheet.voucher

SSIM 0.7014

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher.webp" width="480" alt="mock dark balance-sheet.voucher"></td>
<td><img src="app-captures/dark/balance-sheet.voucher.webp" width="480" alt="app dark balance-sheet.voucher"></td>
</tr>
</table>

## dark / balance-sheet.default

SSIM 0.7170

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.default.webp" width="480" alt="mock dark balance-sheet.default"></td>
<td><img src="app-captures/dark/balance-sheet.default.webp" width="480" alt="app dark balance-sheet.default"></td>
</tr>
</table>

## dark / balance-sheet.group-monthly

SSIM 0.7187

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.group-monthly.webp" width="480" alt="mock dark balance-sheet.group-monthly"></td>
<td><img src="app-captures/dark/balance-sheet.group-monthly.webp" width="480" alt="app dark balance-sheet.group-monthly"></td>
</tr>
</table>

## dark / balance-sheet.voucher-audit-loading

SSIM 0.7216

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-audit-loading.webp" width="480" alt="mock dark balance-sheet.voucher-audit-loading"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-audit-loading.webp" width="480" alt="app dark balance-sheet.voucher-audit-loading"></td>
</tr>
</table>

## dark / balance-sheet.ledger-monthly

SSIM 0.7248

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-monthly.webp" width="480" alt="mock dark balance-sheet.ledger-monthly"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-monthly.webp" width="480" alt="app dark balance-sheet.ledger-monthly"></td>
</tr>
</table>

## dark / balance-sheet.loading

SSIM 0.7250

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.loading.webp" width="480" alt="mock dark balance-sheet.loading"></td>
<td><img src="app-captures/dark/balance-sheet.loading.webp" width="480" alt="app dark balance-sheet.loading"></td>
</tr>
</table>

## dark / ai.purchase-bill.cloud-send

SSIM 0.7255

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.purchase-bill.cloud-send.webp" width="480" alt="mock dark ai.purchase-bill.cloud-send"></td>
<td><img src="app-captures/dark/ai.purchase-bill.cloud-send.webp" width="480" alt="app dark ai.purchase-bill.cloud-send"></td>
</tr>
</table>

## dark / balance-sheet.ledger-monthly-auto-column

SSIM 0.7288

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-monthly-auto-column.webp" width="480" alt="mock dark balance-sheet.ledger-monthly-auto-column"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-monthly-auto-column.webp" width="480" alt="app dark balance-sheet.ledger-monthly-auto-column"></td>
</tr>
</table>

## dark / balance-sheet.voucher-preclose

SSIM 0.7314

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-preclose.webp" width="480" alt="mock dark balance-sheet.voucher-preclose"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-preclose.webp" width="480" alt="app dark balance-sheet.voucher-preclose"></td>
</tr>
</table>

## dark / ai.purchase-bill.cloud-reading

SSIM 0.7359

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.purchase-bill.cloud-reading.webp" width="480" alt="mock dark ai.purchase-bill.cloud-reading"></td>
<td><img src="app-captures/dark/ai.purchase-bill.cloud-reading.webp" width="480" alt="app dark ai.purchase-bill.cloud-reading"></td>
</tr>
</table>

## dark / balance-sheet.ledger

SSIM 0.7390

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger.webp" width="480" alt="mock dark balance-sheet.ledger"></td>
<td><img src="app-captures/dark/balance-sheet.ledger.webp" width="480" alt="app dark balance-sheet.ledger"></td>
</tr>
</table>

## dark / balance-sheet.group

SSIM 0.7414

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.group.webp" width="480" alt="mock dark balance-sheet.group"></td>
<td><img src="app-captures/dark/balance-sheet.group.webp" width="480" alt="app dark balance-sheet.group"></td>
</tr>
</table>

## dark / balance-sheet.group-auto-column

SSIM 0.7423

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.group-auto-column.webp" width="480" alt="mock dark balance-sheet.group-auto-column"></td>
<td><img src="app-captures/dark/balance-sheet.group-auto-column.webp" width="480" alt="app dark balance-sheet.group-auto-column"></td>
</tr>
</table>

## dark / audit.loading

SSIM 0.7511

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/audit.loading.webp" width="480" alt="mock dark audit.loading"></td>
<td><img src="app-captures/dark/audit.loading.webp" width="480" alt="app dark audit.loading"></td>
</tr>
</table>

## dark / balance-sheet.voucher-preclosed

SSIM 0.7551

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.voucher-preclosed.webp" width="480" alt="mock dark balance-sheet.voucher-preclosed"></td>
<td><img src="app-captures/dark/balance-sheet.voucher-preclosed.webp" width="480" alt="app dark balance-sheet.voucher-preclosed"></td>
</tr>
</table>

## dark / ai.ask.unsupported

SSIM 0.7631

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.ask.unsupported.webp" width="480" alt="mock dark ai.ask.unsupported"></td>
<td><img src="app-captures/dark/ai.ask.unsupported.webp" width="480" alt="app dark ai.ask.unsupported"></td>
</tr>
</table>

## dark / ai.purchase-bill.rejected

SSIM 0.7644

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.purchase-bill.rejected.webp" width="480" alt="mock dark ai.purchase-bill.rejected"></td>
<td><img src="app-captures/dark/ai.purchase-bill.rejected.webp" width="480" alt="app dark ai.purchase-bill.rejected"></td>
</tr>
</table>

## dark / ai.purchase-bill.cloud-declined

SSIM 0.7665

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.purchase-bill.cloud-declined.webp" width="480" alt="mock dark ai.purchase-bill.cloud-declined"></td>
<td><img src="app-captures/dark/ai.purchase-bill.cloud-declined.webp" width="480" alt="app dark ai.purchase-bill.cloud-declined"></td>
</tr>
</table>

## dark / ai.quick-entry.not-installed

SSIM 0.7676

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.quick-entry.not-installed.webp" width="480" alt="mock dark ai.quick-entry.not-installed"></td>
<td><img src="app-captures/dark/ai.quick-entry.not-installed.webp" width="480" alt="app dark ai.quick-entry.not-installed"></td>
</tr>
</table>

## dark / ai.ask.failed

SSIM 0.7765

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.ask.failed.webp" width="480" alt="mock dark ai.ask.failed"></td>
<td><img src="app-captures/dark/ai.ask.failed.webp" width="480" alt="app dark ai.ask.failed"></td>
</tr>
</table>

## dark / balance-sheet.ledger-quarterly-configure

SSIM 0.7779

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-quarterly-configure.webp" width="480" alt="mock dark balance-sheet.ledger-quarterly-configure"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-quarterly-configure.webp" width="480" alt="app dark balance-sheet.ledger-quarterly-configure"></td>
</tr>
</table>

## dark / ai.quick-entry.read-failed

SSIM 0.7810

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.quick-entry.read-failed.webp" width="480" alt="mock dark ai.quick-entry.read-failed"></td>
<td><img src="app-captures/dark/ai.quick-entry.read-failed.webp" width="480" alt="app dark ai.quick-entry.read-failed"></td>
</tr>
</table>

## dark / ai.quick-entry.loading

SSIM 0.7821

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.quick-entry.loading.webp" width="480" alt="mock dark ai.quick-entry.loading"></td>
<td><img src="app-captures/dark/ai.quick-entry.loading.webp" width="480" alt="app dark ai.quick-entry.loading"></td>
</tr>
</table>

## dark / ai.ask.idle

SSIM 0.7831

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.ask.idle.webp" width="480" alt="mock dark ai.ask.idle"></td>
<td><img src="app-captures/dark/ai.ask.idle.webp" width="480" alt="app dark ai.ask.idle"></td>
</tr>
</table>

## dark / balance-sheet.ledger-quarterly-total

SSIM 0.7838

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-quarterly-total.webp" width="480" alt="mock dark balance-sheet.ledger-quarterly-total"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-quarterly-total.webp" width="480" alt="app dark balance-sheet.ledger-quarterly-total"></td>
</tr>
</table>

## dark / balance-sheet.ledger-quarterly

SSIM 0.7852

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-quarterly.webp" width="480" alt="mock dark balance-sheet.ledger-quarterly"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-quarterly.webp" width="480" alt="app dark balance-sheet.ledger-quarterly"></td>
</tr>
</table>

## dark / backup.updates-failed

SSIM 0.7853

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.updates-failed.webp" width="480" alt="mock dark backup.updates-failed"></td>
<td><img src="app-captures/dark/backup.updates-failed.webp" width="480" alt="app dark backup.updates-failed"></td>
</tr>
</table>

## dark / audit.integrity

SSIM 0.7927

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/audit.integrity.webp" width="480" alt="mock dark audit.integrity"></td>
<td><img src="app-captures/dark/audit.integrity.webp" width="480" alt="app dark audit.integrity"></td>
</tr>
</table>

## dark / ai.quick-entry.idle

SSIM 0.7964

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.quick-entry.idle.webp" width="480" alt="mock dark ai.quick-entry.idle"></td>
<td><img src="app-captures/dark/ai.quick-entry.idle.webp" width="480" alt="app dark ai.quick-entry.idle"></td>
</tr>
</table>

## dark / batch-summary.default

SSIM 0.8012

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/batch-summary.default.webp" width="480" alt="mock dark batch-summary.default"></td>
<td><img src="app-captures/dark/batch-summary.default.webp" width="480" alt="app dark batch-summary.default"></td>
</tr>
</table>

## dark / ask.gate-reading

SSIM 0.8016

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ask.gate-reading.webp" width="480" alt="mock dark ask.gate-reading"></td>
<td><img src="app-captures/dark/ask.gate-reading.webp" width="480" alt="app dark ask.gate-reading"></td>
</tr>
</table>

## dark / backup.updates-none

SSIM 0.8027

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.updates-none.webp" width="480" alt="mock dark backup.updates-none"></td>
<td><img src="app-captures/dark/backup.updates-none.webp" width="480" alt="app dark backup.updates-none"></td>
</tr>
</table>

## dark / bank.import-error

SSIM 0.8035

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.import-error.webp" width="480" alt="mock dark bank.import-error"></td>
<td><img src="app-captures/dark/bank.import-error.webp" width="480" alt="app dark bank.import-error"></td>
</tr>
</table>

## dark / audit.unsupported

SSIM 0.8121

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/audit.unsupported.webp" width="480" alt="mock dark audit.unsupported"></td>
<td><img src="app-captures/dark/audit.unsupported.webp" width="480" alt="app dark audit.unsupported"></td>
</tr>
</table>

## dark / backup.updates-reduced-motion

SSIM 0.8132

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.updates-reduced-motion.webp" width="480" alt="mock dark backup.updates-reduced-motion"></td>
<td><img src="app-captures/dark/backup.updates-reduced-motion.webp" width="480" alt="app dark backup.updates-reduced-motion"></td>
</tr>
</table>

## dark / ai.home.loading-unnamed

SSIM 0.8132

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.home.loading-unnamed.webp" width="480" alt="mock dark ai.home.loading-unnamed"></td>
<td><img src="app-captures/dark/ai.home.loading-unnamed.webp" width="480" alt="app dark ai.home.loading-unnamed"></td>
</tr>
</table>

## dark / backup.updates-off

SSIM 0.8136

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.updates-off.webp" width="480" alt="mock dark backup.updates-off"></td>
<td><img src="app-captures/dark/backup.updates-off.webp" width="480" alt="app dark backup.updates-off"></td>
</tr>
</table>

## dark / backup.loading

SSIM 0.8154

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/backup.loading.webp" width="480" alt="mock dark backup.loading"></td>
<td><img src="app-captures/dark/backup.loading.webp" width="480" alt="app dark backup.loading"></td>
</tr>
</table>

## dark / bank.empty

SSIM 0.8154

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.empty.webp" width="480" alt="mock dark bank.empty"></td>
<td><img src="app-captures/dark/bank.empty.webp" width="480" alt="app dark bank.empty"></td>
</tr>
</table>

## dark / ai.purchase-bill.choose

SSIM 0.8302

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.purchase-bill.choose.webp" width="480" alt="mock dark ai.purchase-bill.choose"></td>
<td><img src="app-captures/dark/ai.purchase-bill.choose.webp" width="480" alt="app dark ai.purchase-bill.choose"></td>
</tr>
</table>

## dark / ai.purchase-bill.error

SSIM 0.8415

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai.purchase-bill.error.webp" width="480" alt="mock dark ai.purchase-bill.error"></td>
<td><img src="app-captures/dark/ai.purchase-bill.error.webp" width="480" alt="app dark ai.purchase-bill.error"></td>
</tr>
</table>

## dark / bank-chooser.default

SSIM 0.8513

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank-chooser.default.webp" width="480" alt="mock dark bank-chooser.default"></td>
<td><img src="app-captures/dark/bank-chooser.default.webp" width="480" alt="app dark bank-chooser.default"></td>
</tr>
</table>

## dark / ai-settings.off

SSIM 0.8663

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ai-settings.off.webp" width="480" alt="mock dark ai-settings.off"></td>
<td><img src="app-captures/dark/ai-settings.off.webp" width="480" alt="app dark ai-settings.off"></td>
</tr>
</table>

## dark / bills-pending.purchase

SSIM 0.8697

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bills-pending.purchase.webp" width="480" alt="mock dark bills-pending.purchase"></td>
<td><img src="app-captures/dark/bills-pending.purchase.webp" width="480" alt="app dark bills-pending.purchase"></td>
</tr>
</table>

## dark / bills-pending.sales

SSIM 0.8709

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bills-pending.sales.webp" width="480" alt="mock dark bills-pending.sales"></td>
<td><img src="app-captures/dark/bills-pending.sales.webp" width="480" alt="app dark bills-pending.sales"></td>
</tr>
</table>

## dark / bom.default

SSIM not scored

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bom.default.webp" width="480" alt="mock dark bom.default"></td>
<td><img src="app-captures/dark/bom.default.webp" width="480" alt="app dark bom.default"></td>
</tr>
</table>

## Mock states with no app capture yet

### light (0)

None.

### dark (0)

None.

### hc (0)

None.

## App captures with no mock capture

- `dark/bom.validation-error`
- `dark/budget-columns.as-at-group`
- `dark/budget-columns.as-at`
- `dark/budget-columns.group`
- `dark/budget-columns.trial-balance`
- `dark/budget-list.default`
- `dark/budget-list.empty`
- `dark/budget-variance.default`
- `dark/budgets.budget-form`
- `dark/budgets.default`
- `dark/budgets.empty`
- `dark/budgets.line-form`
- `dark/budgets.removed`
- `dark/ca.export`
- `dark/ca.sheet-all-companies`
- `dark/ca.sheet-delete-template`
- `dark/ca.sheet-import`
- `dark/ca.sheet-stock-items`
- `dark/cash-flow.default`
- `dark/cash-flow.summary`
- `dark/cheque-book.default`
- `dark/cheque-book.empty`
- `dark/cheque-book.layout-form`
- `dark/cheque-book.print-form`
- `dark/cheque-book.print-refused`
- `dark/cheque-book.printed`
- `dark/cheque-book.range-form`
- `dark/cheque-book.removed`
- `dark/cheque-register.default`
- `dark/company.changed`
- `dark/company.details`
- `dark/company.loading`
- `dark/company.refused`
- `dark/contra.alter-forex`
- `dark/contra.default`
- `dark/contra.forex`
- `dark/contra.validation-error`
- `dark/cost-centres.breakup`
- `dark/cost-centres.default`
- `dark/cost-centres.ledger-breakup`
- `dark/credit-note.default`
- `dark/credit-note.validation-error`
- `dark/currencies.adjust`
- `dark/currencies.alter`
- `dark/currencies.bills`
- `dark/currencies.default`
- `dark/currencies.ledger`
- `dark/currencies.new`
- `dark/currencies.rates`
- `dark/currencies.voucher-class`
- `dark/day-book.altered-invoice`
- `dark/day-book.cancel-question`
- `dark/day-book.cancelled`
- `dark/day-book.default`
- `dark/day-book.delete-refused`
- `dark/day-book.empty`
- `dark/day-book.month`
- `dark/day-book.print-preview`
- `dark/day-book.type-list`
- `dark/day-book.type`
- `dark/debit-note.default`
- `dark/debit-note.validation-error`
- `dark/einvoice.bulk-imported`
- `dark/einvoice.default`
- `dark/einvoice.export-cancel`
- `dark/einvoice.export`
- `dark/einvoice.exported-cancel`
- `dark/einvoice.exported`
- `dark/einvoice.not-set`
- `dark/einvoice.settings`
- `dark/forex.default`
- `dark/forex.ledger`
- `dark/forex.receivables`
- `dark/forex.vouchers`
- `dark/funds-flow.default`
- `dark/funds-flow.summary`
- `dark/godown-summary.default`
- `dark/godown-summary.detailed`
- `dark/gst.cmp08-no-category`
- `dark/gst.cmp08`
- `dark/gst.gstr1-correction`
- `dark/gst.gstr1-not-loaded`
- `dark/gst.gstr1-quarterly`
- `dark/gst.gstr1`
- `dark/gst.gstr3b-not-loaded`
- `dark/gst.gstr3b-unsupported`
- `dark/gst.gstr3b`
- `dark/gst.recon-empty`
- `dark/gst.recon-error`
- `dark/gst.recon-explain-asking`
- `dark/gst.recon-explain`
- `dark/gst.recon-locked`
- `dark/gst.recon`
- `dark/gst.unpaid-bills-due`
- `dark/gst.unpaid-bills-no-filing`
- `dark/gst.unpaid-bills`
- `dark/hi.balance-sheet.default`
- `dark/hi.bank.default`
- `dark/hi.gst.gstr1`
- `dark/hi.home.default`
- `dark/hi.import.file-backed-up`
- `dark/hi.import.file-error`
- `dark/hi.import.file-imported`
- `dark/hi.import.file-masters`
- `dark/hi.import.file-missing-choice`
- `dark/hi.import.file-overwritten`
- `dark/hi.import.file-transactions`
- `dark/hi.masters.ledgers`
- `dark/hi.payment.account-list`
- `dark/hi.sales-invoice.default`
- `dark/hi.sales-invoice.print-preview`
- `dark/hi.setup.welcome`
- `dark/home.adjust-rule`
- `dark/home.ai-off`
- `dark/home.auditor`
- `dark/home.default`
- `dark/home.empty`
- `dark/home.gst-unsupported`
- `dark/home.host-lost`
- `dark/home.host-sign-in`
- `dark/home.loading-unnamed`
- `dark/home.loading`
- `dark/home.new-tab`
- `dark/home.nudge-open`
- `dark/home.theme-menu`
- `dark/import.check-failed`
- `dark/import.checked-clean`
- `dark/import.checked`
- `dark/import.checking`
- `dark/import.default`
- `dark/import.failed`
- `dark/import.file-backed-up`
- `dark/import.file-error`
- `dark/import.file-imported`
- `dark/import.file-masters`
- `dark/import.file-missing-choice`
- `dark/import.file-overwritten`
- `dark/import.file-transactions`
- `dark/import.imported`
- `dark/import.no-company`
- `dark/import.port-error`
- `dark/import.print-preview`
- `dark/import.pulled-again`
- `dark/import.refused`
- `dark/import.running`
- `dark/import.validation-error`
- `dark/import.wizard-detected`
- `dark/import.wizard-file-chosen`
- `dark/import.wizard-file-imported`
- `dark/import.wizard-map-refused`
- `dark/import.wizard-map`
- `dark/import.wizard-pull-cancelled`
- `dark/import.wizard-pull-cancelling`
- `dark/import.wizard-pulled`
- `dark/import.wizard-pulling`
- `dark/import.wizard-reconcile`
- `dark/journal.alter-tds`
- `dark/journal.alter`
- `dark/journal.bill-wise`
- `dark/journal.default`
- `dark/journal.discard-ask`
- `dark/journal.forex-class-pick`
- `dark/journal.forex-class`
- `dark/journal.manual-override`
- `dark/journal.multi-user`
- `dark/journal.number-taken`
- `dark/journal.print-preview`
- `dark/journal.save-ask`
- `dark/journal.tds-abroad`
- `dark/journal.tds`
- `dark/journal.validation-error`
- `dark/keys.classic`
- `dark/keys.standard-in-use`
- `dark/keys.standard`
- `dark/lan.join-connecting`
- `dark/lan.join-sign-in-wrong`
- `dark/lan.join-sign-in`
- `dark/lan.join-unreachable`
- `dark/lan.join-wrong-code`
- `dark/lan.join`
- `dark/lan.joined`
- `dark/lan.off`
- `dark/lan.on-empty`
- `dark/lan.on`
- `dark/lan.stop-ask`
- `dark/masters.create-item-batches`
- `dark/masters.create-item`
- `dark/masters.create-ledger`
- `dark/masters.empty`
- `dark/masters.export-sales-ledger`
- `dark/masters.gstin-error`
- `dark/masters.item-standard-price`
- `dark/masters.items-empty`
- `dark/masters.items`
- `dark/masters.ledger-detail`
- `dark/masters.ledgers`
- `dark/masters.loading`
- `dark/masters.no-match`
- `dark/masters.overseas-party`
- `dark/masters.party-price-level`
- `dark/masters.rcm-service-ledger`
- `dark/masters.voucher-type-alter`
- `dark/masters.voucher-type-create`
- `dark/masters.voucher-type-manual`
- `dark/order-outstanding.preclose`
- `dark/order-outstanding.preclosed`
- `dark/order-outstanding.purchase`
- `dark/order-outstanding.sales`
- `dark/order.alter`
- `dark/order.purchase-order`
- `dark/order.sales-order`
- `dark/order.validation-error`
- `dark/outstanding.loading`
- `dark/outstanding.payables`
- `dark/outstanding.receivables`
- `dark/palette.commands`
- `dark/palette.default`
- `dark/palette.no-results`
- `dark/palette.search`
- `dark/palette.voucher`
- `dark/payment.account-list`
- `dark/payment.alter-cost-categories`
- `dark/payment.alter-double-entry`
- `dark/payment.bill-wise`
- `dark/payment.cost-centres`
- `dark/payment.create-ledger`
- `dark/payment.default`
- `dark/payment.overdraft`
- `dark/payroll.attendance-autofill`
- `dark/payroll.attendance-list`
- `dark/payroll.attendance-refused`
- `dark/payroll.attendance-voucher`
- `dark/payroll.attendance`
- `dark/payroll.employee-create`
- `dark/payroll.employee-list`
- `dark/payroll.employee-multi-create`
- `dark/payroll.employee-refused`
- `dark/payroll.employee-under-create`
- `dark/payroll.features-refused`
- `dark/payroll.features`
- `dark/payroll.form138-refused`
- `dark/payroll.form138-written`
- `dark/payroll.form138`
- `dark/payroll.group-create`
- `dark/payroll.group-multi-create`
- `dark/payroll.income-tax`
- `dark/payroll.master-in-use`
- `dark/payroll.masters`
- `dark/payroll.multi-create-refused`
- `dark/payroll.not-maintained`
- `dark/payroll.not-set`
- `dark/payroll.pay-head-attendance`
- `dark/payroll.pay-head-computed`
- `dark/payroll.pay-head-list`
- `dark/payroll.pay-head-pt`
- `dark/payroll.pay-head-refused`
- `dark/payroll.pay-sheet`
- `dark/payroll.pay-slip`
- `dark/payroll.pick-employee`
- `dark/payroll.pick-month`
- `dark/payroll.process-dates`
- `dark/payroll.process`
- `dark/payroll.salary-challan`
- `dark/payroll.salary-copy`
- `dark/payroll.salary-edit`
- `dark/payroll.salary-list`
- `dark/payroll.salary-refused`
- `dark/payroll.salary-tax-pay-loading`
- `dark/payroll.salary-tax-pay-no-mode`
- `dark/payroll.salary-tax-pay`
- `dark/payroll.settings-new`
- `dark/payroll.settings-view`
- `dark/payroll.settings`
- `dark/payroll.statutory-off`
- `dark/payroll.statutory`
- `dark/payroll.type-create`
- `dark/payroll.unit-create`
- `dark/payroll.voucher-alter`
- `dark/physical-stock.alter`
- `dark/physical-stock.batch`
- `dark/physical-stock.counted`
- `dark/physical-stock.default`
- `dark/physical-stock.manual-override`
- `dark/physical-stock.multi-user`
- `dark/physical-stock.validation-error`
- `dark/price-list.default`
- `dark/price-list.new-level`
- `dark/price-list.validation-error`
- `dark/profit-and-loss.auto-column`
- `dark/profit-and-loss.default`
- `dark/profit-and-loss.detailed`
- `dark/profit-and-loss.loading`
- `dark/profit-and-loss.monthly-unsupported`
- `dark/profit-and-loss.print-busy`
- `dark/profit-and-loss.print-config`
- `dark/profit-and-loss.print-failed`
- `dark/profit-and-loss.print-preview`
- `dark/profit-and-loss.print-range-error`
- `dark/profit-and-loss.print-saved`
- `dark/profit-and-loss.provisional`
- `dark/purchase.default`
- `dark/purchase.no-gst`
- `dark/purchase.reverse-charge-f12-no`
- `dark/purchase.reverse-charge-f12-yes`
- `dark/purchase.reverse-charge-item`
- `dark/purchase.reverse-charge-no-date`
- `dark/purchase.reverse-charge`
- `dark/purchase.validation-error`
- `dark/ratio-analysis.default`
- `dark/receipt.alter-reconciled`
- `dark/receipt.default`
- `dark/review.default`
- `dark/review.empty`
- `dark/sales-invoice.against-order`
- `dark/sales-invoice.alter-cash`
- `dark/sales-invoice.alter-forex`
- `dark/sales-invoice.alter`
- `dark/sales-invoice.as-voucher-cost-centres`
- `dark/sales-invoice.as-voucher`
- `dark/sales-invoice.b2c`
- `dark/sales-invoice.batch-allocation`
- `dark/sales-invoice.cost-category-pick`
- `dark/sales-invoice.cost-centres`
- `dark/sales-invoice.create-item`
- `dark/sales-invoice.default`
- `dark/sales-invoice.einvoice-not-ready`
- `dark/sales-invoice.export-port-error`
- `dark/sales-invoice.export`
- `dark/sales-invoice.forex-bills`
- `dark/sales-invoice.godown-allocation`
- `dark/sales-invoice.gst-inter-state`
- `dark/sales-invoice.item-list`
- `dark/sales-invoice.loading`
- `dark/sales-invoice.manual-override`
- `dark/sales-invoice.mode-list`
- `dark/sales-invoice.multi-user`
- `dark/sales-invoice.no-gst-as-voucher`
- `dark/sales-invoice.no-gst`
- `dark/sales-invoice.period-locked`
- `dark/sales-invoice.price-level`
- `dark/sales-invoice.print-forex`
- `dark/sales-invoice.print-preview`
- `dark/sales-invoice.save-confirm`
- `dark/sales-invoice.saved`
- `dark/sales-invoice.tcs`
- `dark/sales-invoice.tracking`
- `dark/sales-invoice.validation-error`
- `dark/security.change-password`
- `dark/security.encrypt`
- `dark/security.encrypted`
- `dark/security.level`
- `dark/security.off-confirm`
- `dark/security.off`
- `dark/security.recover`
- `dark/security.recovery-key`
- `dark/security.sign-in-wrong`
- `dark/security.sign-in`
- `dark/security.unlock-wrong`
- `dark/security.unlock`
- `dark/security.user-alter`
- `dark/security.user-new`
- `dark/security.users`
- `dark/security.vault-password`
- `dark/setup.backup`
- `dark/setup.company-composition`
- `dark/setup.company-new`
- `dark/setup.company-state-list`
- `dark/setup.company`
- `dark/setup.done`
- `dark/setup.features`
- `dark/setup.gstin-error`
- `dark/setup.keyboard`
- `dark/setup.new-tab`
- `dark/setup.rail`
- `dark/setup.welcome`
- `dark/small.balance-sheet.default`
- `dark/small.home.default`
- `dark/small.sales-invoice.default`
- `dark/start.opening`
- `dark/start.recent`
- `dark/start.switch-empty`
- `dark/start.switch`
- `dark/stock-journal.alter-alloc-rate`
- `dark/stock-journal.alter-godowns`
- `dark/stock-journal.alter-mfg-additional`
- `dark/stock-journal.alter-mfg`
- `dark/stock-journal.alter`
- `dark/stock-journal.batch`
- `dark/stock-journal.default`
- `dark/stock-journal.manual-override`
- `dark/stock-journal.manufacture-unsupported`
- `dark/stock-journal.manufacture`
- `dark/stock-journal.multi-user`
- `dark/stock-journal.production`
- `dark/stock-journal.transfer`
- `dark/stock-journal.validation-error`
- `dark/stock-note.against-order`
- `dark/stock-note.alter`
- `dark/stock-note.batch-new`
- `dark/stock-note.batch`
- `dark/stock-note.delivery-note`
- `dark/stock-note.manual-override`
- `dark/stock-note.multi-user`
- `dark/stock-note.order-nos`
- `dark/stock-note.preclose`
- `dark/stock-note.receipt-note`
- `dark/stock-note.rejection-in`
- `dark/stock-note.rejection-out`
- `dark/stock-note.validation-error`
- `dark/stock-summary.default`
- `dark/stock-summary.loading`
- `dark/stock-summary.provisional`
- `dark/tds.challan-reconcile`
- `dark/tds.challans`
- `dark/tds.details`
- `dark/tds.loading`
- `dark/tds.not-enabled`
- `dark/tds.outstandings`
- `dark/tds.payment-no-mode`
- `dark/tds.payment`
- `dark/tds.return-abroad`
- `dark/tds.return`
- `dark/tds.role`
- `dark/tds.statement-27q`
- `dark/tds.statement-abroad`
- `dark/tds.statement-refused`
- `dark/tds.statement-written`
- `dark/tds.statement`
- `dark/tds.tcs-details`
- `dark/tds.tcs-role`
- `dark/trial-balance.auto-column`
- `dark/trial-balance.daily`
- `dark/trial-balance.default`
- `dark/trial-balance.loading`
- `dark/trial-balance.monthly`
- `dark/voucher-type-pick.other`
- `dark/voucher-type-pick.sales`
- `hc/ai-settings.off`
- `hc/ai.ai-settings.cloud-edit`
- `hc/ai.ai-settings.cloud`
- `hc/ai.ai-settings.local-download-failed`
- `hc/ai.ai-settings.local-downloading`
- `hc/ai.ai-settings.local-ready`
- `hc/ai.ai-settings.local`
- `hc/ai.ask.failed`
- `hc/ai.ask.idle`
- `hc/ai.ask.result`
- `hc/ai.ask.unsupported`
- `hc/ai.home.loading-unnamed`
- `hc/ai.purchase-bill.choose`
- `hc/ai.purchase-bill.cloud-declined`
- `hc/ai.purchase-bill.cloud-reading`
- `hc/ai.purchase-bill.cloud-send`
- `hc/ai.purchase-bill.error`
- `hc/ai.purchase-bill.ledger-lines`
- `hc/ai.purchase-bill.needs-review`
- `hc/ai.purchase-bill.reading`
- `hc/ai.purchase-bill.rejected`
- `hc/ai.quick-entry.accepted`
- `hc/ai.quick-entry.idle`
- `hc/ai.quick-entry.loading`
- `hc/ai.quick-entry.not-installed`
- `hc/ai.quick-entry.proposal`
- `hc/ai.quick-entry.read-failed`
- `hc/ai.quick-entry.rejected`
- `hc/ai.quick-entry.unknown-ledger`
- `hc/ai.review.default`
- `hc/ask.gate-reading`
- `hc/audit.default`
- `hc/audit.integrity`
- `hc/audit.loading`
- `hc/audit.unsupported`
- `hc/backup.backed-up`
- `hc/backup.default`
- `hc/backup.loading`
- `hc/backup.monthly-dates`
- `hc/backup.restore-encrypted`
- `hc/backup.restore-refused`
- `hc/backup.restore`
- `hc/backup.restored`
- `hc/backup.updates-available`
- `hc/backup.updates-failed`
- `hc/backup.updates-file-differs`
- `hc/backup.updates-file-matches`
- `hc/backup.updates-none`
- `hc/backup.updates-off`
- `hc/backup.updates-reduced-motion`
- `hc/backup.upgraded`
- `hc/backup.weekly-days`
- `hc/balance-sheet.auto-column`
- `hc/balance-sheet.default`
- `hc/balance-sheet.detailed`
- `hc/balance-sheet.group-auto-column`
- `hc/balance-sheet.group-monthly`
- `hc/balance-sheet.group`
- `hc/balance-sheet.ledger-daily-configure`
- `hc/balance-sheet.ledger-daily-highlow`
- `hc/balance-sheet.ledger-daily`
- `hc/balance-sheet.ledger-monthly-auto-column`
- `hc/balance-sheet.ledger-monthly`
- `hc/balance-sheet.ledger-quarterly-configure`
- `hc/balance-sheet.ledger-quarterly-total`
- `hc/balance-sheet.ledger-quarterly`
- `hc/balance-sheet.ledger`
- `hc/balance-sheet.loading`
- `hc/balance-sheet.monthly`
- `hc/balance-sheet.provisional`
- `hc/balance-sheet.voucher-audit-loading`
- `hc/balance-sheet.voucher-einvoice-exported`
- `hc/balance-sheet.voucher-ewb-cancel`
- `hc/balance-sheet.voucher-ewb-extend`
- `hc/balance-sheet.voucher-ewb-partb`
- `hc/balance-sheet.voucher-irn-cancel`
- `hc/balance-sheet.voucher-irn-cancelled`
- `hc/balance-sheet.voucher-irn-mismatch`
- `hc/balance-sheet.voucher-irn-recorded`
- `hc/balance-sheet.voucher-irn-refused`
- `hc/balance-sheet.voucher-irn-type`
- `hc/balance-sheet.voucher-preclose`
- `hc/balance-sheet.voucher-preclosed`
- `hc/balance-sheet.voucher-price-level`
- `hc/balance-sheet.voucher`
- `hc/bank-chooser.default`
- `hc/bank.ai-suggestions`
- `hc/bank.brs-exported`
- `hc/bank.brs`
- `hc/bank.create-voucher`
- `hc/bank.default`
- `hc/bank.empty`
- `hc/bank.import-error`
- `hc/bank.offline-ai`
- `hc/bank.rule-voucher`
- `hc/bank.rules`
- `hc/batch-summary.default`
- `hc/bills-pending.purchase`
- `hc/bills-pending.sales`
- `hc/bom.default`
- `hc/bom.validation-error`
- `hc/budget-columns.as-at-group`
- `hc/budget-columns.as-at`
- `hc/budget-columns.group`
- `hc/budget-columns.trial-balance`
- `hc/budget-list.default`
- `hc/budget-list.empty`
- `hc/budget-variance.default`
- `hc/budgets.budget-form`
- `hc/budgets.default`
- `hc/budgets.empty`
- `hc/budgets.line-form`
- `hc/budgets.removed`
- `hc/ca.export`
- `hc/ca.sheet-all-companies`
- `hc/ca.sheet-delete-template`
- `hc/ca.sheet-import`
- `hc/ca.sheet-stock-items`
- `hc/cash-flow.default`
- `hc/cash-flow.summary`
- `hc/cheque-book.default`
- `hc/cheque-book.empty`
- `hc/cheque-book.layout-form`
- `hc/cheque-book.print-form`
- `hc/cheque-book.print-refused`
- `hc/cheque-book.printed`
- `hc/cheque-book.range-form`
- `hc/cheque-book.removed`
- `hc/cheque-register.default`
- `hc/company.changed`
- `hc/company.details`
- `hc/company.loading`
- `hc/company.refused`
- `hc/contra.alter-forex`
- `hc/contra.default`
- `hc/contra.forex`
- `hc/contra.validation-error`
- `hc/cost-centres.breakup`
- `hc/cost-centres.default`
- `hc/cost-centres.ledger-breakup`
- `hc/credit-note.default`
- `hc/credit-note.validation-error`
- `hc/currencies.adjust`
- `hc/currencies.alter`
- `hc/currencies.bills`
- `hc/currencies.default`
- `hc/currencies.ledger`
- `hc/currencies.new`
- `hc/currencies.rates`
- `hc/currencies.voucher-class`
- `hc/day-book.altered-invoice`
- `hc/day-book.cancel-question`
- `hc/day-book.cancelled`
- `hc/day-book.default`
- `hc/day-book.delete-refused`
- `hc/day-book.empty`
- `hc/day-book.month`
- `hc/day-book.print-preview`
- `hc/day-book.type-list`
- `hc/day-book.type`
- `hc/debit-note.default`
- `hc/debit-note.validation-error`
- `hc/einvoice.bulk-imported`
- `hc/einvoice.default`
- `hc/einvoice.export-cancel`
- `hc/einvoice.export`
- `hc/einvoice.exported-cancel`
- `hc/einvoice.exported`
- `hc/einvoice.not-set`
- `hc/einvoice.settings`
- `hc/forex.default`
- `hc/forex.ledger`
- `hc/forex.receivables`
- `hc/forex.vouchers`
- `hc/funds-flow.default`
- `hc/funds-flow.summary`
- `hc/godown-summary.default`
- `hc/godown-summary.detailed`
- `hc/gst.cmp08-no-category`
- `hc/gst.cmp08`
- `hc/gst.gstr1-correction`
- `hc/gst.gstr1-not-loaded`
- `hc/gst.gstr1-quarterly`
- `hc/gst.gstr1`
- `hc/gst.gstr3b-not-loaded`
- `hc/gst.gstr3b-unsupported`
- `hc/gst.gstr3b`
- `hc/gst.recon-empty`
- `hc/gst.recon-error`
- `hc/gst.recon-explain-asking`
- `hc/gst.recon-explain`
- `hc/gst.recon-locked`
- `hc/gst.recon`
- `hc/gst.unpaid-bills-due`
- `hc/gst.unpaid-bills-no-filing`
- `hc/gst.unpaid-bills`
- `hc/hi.balance-sheet.default`
- `hc/hi.bank.default`
- `hc/hi.gst.gstr1`
- `hc/hi.home.default`
- `hc/hi.import.file-backed-up`
- `hc/hi.import.file-error`
- `hc/hi.import.file-imported`
- `hc/hi.import.file-masters`
- `hc/hi.import.file-missing-choice`
- `hc/hi.import.file-overwritten`
- `hc/hi.import.file-transactions`
- `hc/hi.masters.ledgers`
- `hc/hi.payment.account-list`
- `hc/hi.sales-invoice.default`
- `hc/hi.sales-invoice.print-preview`
- `hc/hi.setup.welcome`
- `hc/home.adjust-rule`
- `hc/home.ai-off`
- `hc/home.auditor`
- `hc/home.default`
- `hc/home.empty`
- `hc/home.gst-unsupported`
- `hc/home.host-lost`
- `hc/home.host-sign-in`
- `hc/home.loading-unnamed`
- `hc/home.loading`
- `hc/home.new-tab`
- `hc/home.nudge-open`
- `hc/home.theme-menu`
- `hc/import.check-failed`
- `hc/import.checked-clean`
- `hc/import.checked`
- `hc/import.checking`
- `hc/import.default`
- `hc/import.failed`
- `hc/import.file-backed-up`
- `hc/import.file-error`
- `hc/import.file-imported`
- `hc/import.file-masters`
- `hc/import.file-missing-choice`
- `hc/import.file-overwritten`
- `hc/import.file-transactions`
- `hc/import.imported`
- `hc/import.no-company`
- `hc/import.port-error`
- `hc/import.print-preview`
- `hc/import.pulled-again`
- `hc/import.refused`
- `hc/import.running`
- `hc/import.validation-error`
- `hc/import.wizard-detected`
- `hc/import.wizard-file-chosen`
- `hc/import.wizard-file-imported`
- `hc/import.wizard-map-refused`
- `hc/import.wizard-map`
- `hc/import.wizard-pull-cancelled`
- `hc/import.wizard-pull-cancelling`
- `hc/import.wizard-pulled`
- `hc/import.wizard-pulling`
- `hc/import.wizard-reconcile`
- `hc/journal.alter-tds`
- `hc/journal.alter`
- `hc/journal.bill-wise`
- `hc/journal.default`
- `hc/journal.discard-ask`
- `hc/journal.forex-class-pick`
- `hc/journal.forex-class`
- `hc/journal.manual-override`
- `hc/journal.multi-user`
- `hc/journal.number-taken`
- `hc/journal.print-preview`
- `hc/journal.save-ask`
- `hc/journal.tds-abroad`
- `hc/journal.tds`
- `hc/journal.validation-error`
- `hc/keys.classic`
- `hc/keys.standard-in-use`
- `hc/keys.standard`
- `hc/lan.join-connecting`
- `hc/lan.join-sign-in-wrong`
- `hc/lan.join-sign-in`
- `hc/lan.join-unreachable`
- `hc/lan.join-wrong-code`
- `hc/lan.join`
- `hc/lan.joined`
- `hc/lan.off`
- `hc/lan.on-empty`
- `hc/lan.on`
- `hc/lan.stop-ask`
- `hc/masters.create-item-batches`
- `hc/masters.create-item`
- `hc/masters.create-ledger`
- `hc/masters.empty`
- `hc/masters.export-sales-ledger`
- `hc/masters.gstin-error`
- `hc/masters.item-standard-price`
- `hc/masters.items-empty`
- `hc/masters.items`
- `hc/masters.ledger-detail`
- `hc/masters.ledgers`
- `hc/masters.loading`
- `hc/masters.no-match`
- `hc/masters.overseas-party`
- `hc/masters.party-price-level`
- `hc/masters.rcm-service-ledger`
- `hc/masters.voucher-type-alter`
- `hc/masters.voucher-type-create`
- `hc/masters.voucher-type-manual`
- `hc/order-outstanding.preclose`
- `hc/order-outstanding.preclosed`
- `hc/order-outstanding.purchase`
- `hc/order-outstanding.sales`
- `hc/order.alter`
- `hc/order.purchase-order`
- `hc/order.sales-order`
- `hc/order.validation-error`
- `hc/outstanding.loading`
- `hc/outstanding.payables`
- `hc/outstanding.receivables`
- `hc/palette.commands`
- `hc/palette.default`
- `hc/palette.no-results`
- `hc/palette.search`
- `hc/palette.voucher`
- `hc/payment.account-list`
- `hc/payment.alter-cost-categories`
- `hc/payment.alter-double-entry`
- `hc/payment.bill-wise`
- `hc/payment.cost-centres`
- `hc/payment.create-ledger`
- `hc/payment.default`
- `hc/payment.overdraft`
- `hc/payroll.attendance-autofill`
- `hc/payroll.attendance-list`
- `hc/payroll.attendance-refused`
- `hc/payroll.attendance-voucher`
- `hc/payroll.attendance`
- `hc/payroll.employee-create`
- `hc/payroll.employee-list`
- `hc/payroll.employee-multi-create`
- `hc/payroll.employee-refused`
- `hc/payroll.employee-under-create`
- `hc/payroll.features-refused`
- `hc/payroll.features`
- `hc/payroll.form138-refused`
- `hc/payroll.form138-written`
- `hc/payroll.form138`
- `hc/payroll.group-create`
- `hc/payroll.group-multi-create`
- `hc/payroll.income-tax`
- `hc/payroll.master-in-use`
- `hc/payroll.masters`
- `hc/payroll.multi-create-refused`
- `hc/payroll.not-maintained`
- `hc/payroll.not-set`
- `hc/payroll.pay-head-attendance`
- `hc/payroll.pay-head-computed`
- `hc/payroll.pay-head-list`
- `hc/payroll.pay-head-pt`
- `hc/payroll.pay-head-refused`
- `hc/payroll.pay-sheet`
- `hc/payroll.pay-slip`
- `hc/payroll.pick-employee`
- `hc/payroll.pick-month`
- `hc/payroll.process-dates`
- `hc/payroll.process`
- `hc/payroll.salary-challan`
- `hc/payroll.salary-copy`
- `hc/payroll.salary-edit`
- `hc/payroll.salary-list`
- `hc/payroll.salary-refused`
- `hc/payroll.salary-tax-pay-loading`
- `hc/payroll.salary-tax-pay-no-mode`
- `hc/payroll.salary-tax-pay`
- `hc/payroll.settings-new`
- `hc/payroll.settings-view`
- `hc/payroll.settings`
- `hc/payroll.statutory-off`
- `hc/payroll.statutory`
- `hc/payroll.type-create`
- `hc/payroll.unit-create`
- `hc/payroll.voucher-alter`
- `hc/physical-stock.alter`
- `hc/physical-stock.batch`
- `hc/physical-stock.counted`
- `hc/physical-stock.default`
- `hc/physical-stock.manual-override`
- `hc/physical-stock.multi-user`
- `hc/physical-stock.validation-error`
- `hc/price-list.default`
- `hc/price-list.new-level`
- `hc/price-list.validation-error`
- `hc/profit-and-loss.auto-column`
- `hc/profit-and-loss.default`
- `hc/profit-and-loss.detailed`
- `hc/profit-and-loss.loading`
- `hc/profit-and-loss.monthly-unsupported`
- `hc/profit-and-loss.print-busy`
- `hc/profit-and-loss.print-config`
- `hc/profit-and-loss.print-failed`
- `hc/profit-and-loss.print-preview`
- `hc/profit-and-loss.print-range-error`
- `hc/profit-and-loss.print-saved`
- `hc/profit-and-loss.provisional`
- `hc/purchase.default`
- `hc/purchase.no-gst`
- `hc/purchase.reverse-charge-f12-no`
- `hc/purchase.reverse-charge-f12-yes`
- `hc/purchase.reverse-charge-item`
- `hc/purchase.reverse-charge-no-date`
- `hc/purchase.reverse-charge`
- `hc/purchase.validation-error`
- `hc/ratio-analysis.default`
- `hc/receipt.alter-reconciled`
- `hc/receipt.default`
- `hc/review.default`
- `hc/review.empty`
- `hc/sales-invoice.against-order`
- `hc/sales-invoice.alter-cash`
- `hc/sales-invoice.alter-forex`
- `hc/sales-invoice.alter`
- `hc/sales-invoice.as-voucher-cost-centres`
- `hc/sales-invoice.as-voucher`
- `hc/sales-invoice.b2c`
- `hc/sales-invoice.batch-allocation`
- `hc/sales-invoice.cost-category-pick`
- `hc/sales-invoice.cost-centres`
- `hc/sales-invoice.create-item`
- `hc/sales-invoice.default`
- `hc/sales-invoice.einvoice-not-ready`
- `hc/sales-invoice.export-port-error`
- `hc/sales-invoice.export`
- `hc/sales-invoice.forex-bills`
- `hc/sales-invoice.godown-allocation`
- `hc/sales-invoice.gst-inter-state`
- `hc/sales-invoice.item-list`
- `hc/sales-invoice.loading`
- `hc/sales-invoice.manual-override`
- `hc/sales-invoice.mode-list`
- `hc/sales-invoice.multi-user`
- `hc/sales-invoice.no-gst-as-voucher`
- `hc/sales-invoice.no-gst`
- `hc/sales-invoice.period-locked`
- `hc/sales-invoice.price-level`
- `hc/sales-invoice.print-forex`
- `hc/sales-invoice.print-preview`
- `hc/sales-invoice.save-confirm`
- `hc/sales-invoice.saved`
- `hc/sales-invoice.tcs`
- `hc/sales-invoice.tracking`
- `hc/sales-invoice.validation-error`
- `hc/security.change-password`
- `hc/security.encrypt`
- `hc/security.encrypted`
- `hc/security.level`
- `hc/security.off-confirm`
- `hc/security.off`
- `hc/security.recover`
- `hc/security.recovery-key`
- `hc/security.sign-in-wrong`
- `hc/security.sign-in`
- `hc/security.unlock-wrong`
- `hc/security.unlock`
- `hc/security.user-alter`
- `hc/security.user-new`
- `hc/security.users`
- `hc/security.vault-password`
- `hc/setup.backup`
- `hc/setup.company-composition`
- `hc/setup.company-new`
- `hc/setup.company-state-list`
- `hc/setup.company`
- `hc/setup.done`
- `hc/setup.features`
- `hc/setup.gstin-error`
- `hc/setup.keyboard`
- `hc/setup.new-tab`
- `hc/setup.rail`
- `hc/setup.welcome`
- `hc/small.balance-sheet.default`
- `hc/small.home.default`
- `hc/small.sales-invoice.default`
- `hc/start.opening`
- `hc/start.recent`
- `hc/start.switch-empty`
- `hc/start.switch`
- `hc/stock-journal.alter-alloc-rate`
- `hc/stock-journal.alter-godowns`
- `hc/stock-journal.alter-mfg-additional`
- `hc/stock-journal.alter-mfg`
- `hc/stock-journal.alter`
- `hc/stock-journal.batch`
- `hc/stock-journal.default`
- `hc/stock-journal.manual-override`
- `hc/stock-journal.manufacture-unsupported`
- `hc/stock-journal.manufacture`
- `hc/stock-journal.multi-user`
- `hc/stock-journal.production`
- `hc/stock-journal.transfer`
- `hc/stock-journal.validation-error`
- `hc/stock-note.against-order`
- `hc/stock-note.alter`
- `hc/stock-note.batch-new`
- `hc/stock-note.batch`
- `hc/stock-note.delivery-note`
- `hc/stock-note.manual-override`
- `hc/stock-note.multi-user`
- `hc/stock-note.order-nos`
- `hc/stock-note.preclose`
- `hc/stock-note.receipt-note`
- `hc/stock-note.rejection-in`
- `hc/stock-note.rejection-out`
- `hc/stock-note.validation-error`
- `hc/stock-summary.default`
- `hc/stock-summary.loading`
- `hc/stock-summary.provisional`
- `hc/tds.challan-reconcile`
- `hc/tds.challans`
- `hc/tds.details`
- `hc/tds.loading`
- `hc/tds.not-enabled`
- `hc/tds.outstandings`
- `hc/tds.payment-no-mode`
- `hc/tds.payment`
- `hc/tds.return-abroad`
- `hc/tds.return`
- `hc/tds.role`
- `hc/tds.statement-27q`
- `hc/tds.statement-abroad`
- `hc/tds.statement-refused`
- `hc/tds.statement-written`
- `hc/tds.statement`
- `hc/tds.tcs-details`
- `hc/tds.tcs-role`
- `hc/trial-balance.auto-column`
- `hc/trial-balance.daily`
- `hc/trial-balance.default`
- `hc/trial-balance.loading`
- `hc/trial-balance.monthly`
- `hc/voucher-type-pick.other`
- `hc/voucher-type-pick.sales`
- `light/ai-settings.off`
- `light/ai.ai-settings.cloud-edit`
- `light/ai.ai-settings.cloud`
- `light/ai.ai-settings.local-download-failed`
- `light/ai.ai-settings.local-downloading`
- `light/ai.ai-settings.local-ready`
- `light/ai.ai-settings.local`
- `light/ai.ask.failed`
- `light/ai.ask.idle`
- `light/ai.ask.result`
- `light/ai.ask.unsupported`
- `light/ai.home.loading-unnamed`
- `light/ai.purchase-bill.choose`
- `light/ai.purchase-bill.cloud-declined`
- `light/ai.purchase-bill.cloud-reading`
- `light/ai.purchase-bill.cloud-send`
- `light/ai.purchase-bill.error`
- `light/ai.purchase-bill.ledger-lines`
- `light/ai.purchase-bill.needs-review`
- `light/ai.purchase-bill.reading`
- `light/ai.purchase-bill.rejected`
- `light/ai.quick-entry.accepted`
- `light/ai.quick-entry.idle`
- `light/ai.quick-entry.loading`
- `light/ai.quick-entry.not-installed`
- `light/ai.quick-entry.proposal`
- `light/ai.quick-entry.read-failed`
- `light/ai.quick-entry.rejected`
- `light/ai.quick-entry.unknown-ledger`
- `light/ai.review.default`
- `light/ask.gate-reading`
- `light/audit.default`
- `light/audit.integrity`
- `light/audit.loading`
- `light/audit.unsupported`
- `light/backup.backed-up`
- `light/backup.default`
- `light/backup.loading`
- `light/backup.monthly-dates`
- `light/backup.restore-encrypted`
- `light/backup.restore-refused`
- `light/backup.restore`
- `light/backup.restored`
- `light/backup.updates-available`
- `light/backup.updates-failed`
- `light/backup.updates-file-differs`
- `light/backup.updates-file-matches`
- `light/backup.updates-none`
- `light/backup.updates-off`
- `light/backup.updates-reduced-motion`
- `light/backup.upgraded`
- `light/backup.weekly-days`
- `light/balance-sheet.auto-column`
- `light/balance-sheet.default`
- `light/balance-sheet.detailed`
- `light/balance-sheet.group-auto-column`
- `light/balance-sheet.group-monthly`
- `light/balance-sheet.group`
- `light/balance-sheet.ledger-daily-configure`
- `light/balance-sheet.ledger-daily-highlow`
- `light/balance-sheet.ledger-daily`
- `light/balance-sheet.ledger-monthly-auto-column`
- `light/balance-sheet.ledger-monthly`
- `light/balance-sheet.ledger-quarterly-configure`
- `light/balance-sheet.ledger-quarterly-total`
- `light/balance-sheet.ledger-quarterly`
- `light/balance-sheet.ledger`
- `light/balance-sheet.loading`
- `light/balance-sheet.monthly`
- `light/balance-sheet.provisional`
- `light/balance-sheet.voucher-audit-loading`
- `light/balance-sheet.voucher-einvoice-exported`
- `light/balance-sheet.voucher-ewb-cancel`
- `light/balance-sheet.voucher-ewb-extend`
- `light/balance-sheet.voucher-ewb-partb`
- `light/balance-sheet.voucher-irn-cancel`
- `light/balance-sheet.voucher-irn-cancelled`
- `light/balance-sheet.voucher-irn-mismatch`
- `light/balance-sheet.voucher-irn-recorded`
- `light/balance-sheet.voucher-irn-refused`
- `light/balance-sheet.voucher-irn-type`
- `light/balance-sheet.voucher-preclose`
- `light/balance-sheet.voucher-preclosed`
- `light/balance-sheet.voucher-price-level`
- `light/balance-sheet.voucher`
- `light/bank-chooser.default`
- `light/bank.ai-suggestions`
- `light/bank.brs-exported`
- `light/bank.brs`
- `light/bank.create-voucher`
- `light/bank.default`
- `light/bank.empty`
- `light/bank.import-error`
- `light/bank.offline-ai`
- `light/bank.rule-voucher`
- `light/bank.rules`
- `light/batch-summary.default`
- `light/bills-pending.purchase`
- `light/bills-pending.sales`
- `light/bom.default`
- `light/bom.validation-error`
- `light/budget-columns.as-at-group`
- `light/budget-columns.as-at`
- `light/budget-columns.group`
- `light/budget-columns.trial-balance`
- `light/budget-list.default`
- `light/budget-list.empty`
- `light/budget-variance.default`
- `light/budgets.budget-form`
- `light/budgets.default`
- `light/budgets.empty`
- `light/budgets.line-form`
- `light/budgets.removed`
- `light/ca.export`
- `light/ca.sheet-all-companies`
- `light/ca.sheet-delete-template`
- `light/ca.sheet-import`
- `light/ca.sheet-stock-items`
- `light/cash-flow.default`
- `light/cash-flow.summary`
- `light/cheque-book.default`
- `light/cheque-book.empty`
- `light/cheque-book.layout-form`
- `light/cheque-book.print-form`
- `light/cheque-book.print-refused`
- `light/cheque-book.printed`
- `light/cheque-book.range-form`
- `light/cheque-book.removed`
- `light/cheque-register.default`
- `light/company.changed`
- `light/company.details`
- `light/company.loading`
- `light/company.refused`
- `light/contra.alter-forex`
- `light/contra.default`
- `light/contra.forex`
- `light/contra.validation-error`
- `light/cost-centres.breakup`
- `light/cost-centres.default`
- `light/cost-centres.ledger-breakup`
- `light/credit-note.default`
- `light/credit-note.validation-error`
- `light/currencies.adjust`
- `light/currencies.alter`
- `light/currencies.bills`
- `light/currencies.default`
- `light/currencies.ledger`
- `light/currencies.new`
- `light/currencies.rates`
- `light/currencies.voucher-class`
- `light/day-book.altered-invoice`
- `light/day-book.cancel-question`
- `light/day-book.cancelled`
- `light/day-book.default`
- `light/day-book.delete-refused`
- `light/day-book.empty`
- `light/day-book.month`
- `light/day-book.print-preview`
- `light/day-book.type-list`
- `light/day-book.type`
- `light/debit-note.default`
- `light/debit-note.validation-error`
- `light/einvoice.bulk-imported`
- `light/einvoice.default`
- `light/einvoice.export-cancel`
- `light/einvoice.export`
- `light/einvoice.exported-cancel`
- `light/einvoice.exported`
- `light/einvoice.not-set`
- `light/einvoice.settings`
- `light/forex.default`
- `light/forex.ledger`
- `light/forex.receivables`
- `light/forex.vouchers`
- `light/funds-flow.default`
- `light/funds-flow.summary`
- `light/godown-summary.default`
- `light/godown-summary.detailed`
- `light/gst.cmp08-no-category`
- `light/gst.cmp08`
- `light/gst.gstr1-correction`
- `light/gst.gstr1-not-loaded`
- `light/gst.gstr1-quarterly`
- `light/gst.gstr1`
- `light/gst.gstr3b-not-loaded`
- `light/gst.gstr3b-unsupported`
- `light/gst.gstr3b`
- `light/gst.recon-empty`
- `light/gst.recon-error`
- `light/gst.recon-explain-asking`
- `light/gst.recon-explain`
- `light/gst.recon-locked`
- `light/gst.recon`
- `light/gst.unpaid-bills-due`
- `light/gst.unpaid-bills-no-filing`
- `light/gst.unpaid-bills`
- `light/hi.balance-sheet.default`
- `light/hi.bank.default`
- `light/hi.gst.gstr1`
- `light/hi.home.default`
- `light/hi.import.file-backed-up`
- `light/hi.import.file-error`
- `light/hi.import.file-imported`
- `light/hi.import.file-masters`
- `light/hi.import.file-missing-choice`
- `light/hi.import.file-overwritten`
- `light/hi.import.file-transactions`
- `light/hi.masters.ledgers`
- `light/hi.payment.account-list`
- `light/hi.sales-invoice.default`
- `light/hi.sales-invoice.print-preview`
- `light/hi.setup.welcome`
- `light/home.adjust-rule`
- `light/home.ai-off`
- `light/home.auditor`
- `light/home.default`
- `light/home.empty`
- `light/home.gst-unsupported`
- `light/home.host-lost`
- `light/home.host-sign-in`
- `light/home.loading-unnamed`
- `light/home.loading`
- `light/home.new-tab`
- `light/home.nudge-open`
- `light/home.theme-menu`
- `light/import.check-failed`
- `light/import.checked-clean`
- `light/import.checked`
- `light/import.checking`
- `light/import.default`
- `light/import.failed`
- `light/import.file-backed-up`
- `light/import.file-error`
- `light/import.file-imported`
- `light/import.file-masters`
- `light/import.file-missing-choice`
- `light/import.file-overwritten`
- `light/import.file-transactions`
- `light/import.imported`
- `light/import.no-company`
- `light/import.port-error`
- `light/import.print-preview`
- `light/import.pulled-again`
- `light/import.refused`
- `light/import.running`
- `light/import.validation-error`
- `light/import.wizard-detected`
- `light/import.wizard-file-chosen`
- `light/import.wizard-file-imported`
- `light/import.wizard-map-refused`
- `light/import.wizard-map`
- `light/import.wizard-pull-cancelled`
- `light/import.wizard-pull-cancelling`
- `light/import.wizard-pulled`
- `light/import.wizard-pulling`
- `light/import.wizard-reconcile`
- `light/journal.alter-tds`
- `light/journal.alter`
- `light/journal.bill-wise`
- `light/journal.default`
- `light/journal.discard-ask`
- `light/journal.forex-class-pick`
- `light/journal.forex-class`
- `light/journal.manual-override`
- `light/journal.multi-user`
- `light/journal.number-taken`
- `light/journal.print-preview`
- `light/journal.save-ask`
- `light/journal.tds-abroad`
- `light/journal.tds`
- `light/journal.validation-error`
- `light/keys.classic`
- `light/keys.standard-in-use`
- `light/keys.standard`
- `light/lan.join-connecting`
- `light/lan.join-sign-in-wrong`
- `light/lan.join-sign-in`
- `light/lan.join-unreachable`
- `light/lan.join-wrong-code`
- `light/lan.join`
- `light/lan.joined`
- `light/lan.off`
- `light/lan.on-empty`
- `light/lan.on`
- `light/lan.stop-ask`
- `light/masters.create-item-batches`
- `light/masters.create-item`
- `light/masters.create-ledger`
- `light/masters.empty`
- `light/masters.export-sales-ledger`
- `light/masters.gstin-error`
- `light/masters.item-standard-price`
- `light/masters.items-empty`
- `light/masters.items`
- `light/masters.ledger-detail`
- `light/masters.ledgers`
- `light/masters.loading`
- `light/masters.no-match`
- `light/masters.overseas-party`
- `light/masters.party-price-level`
- `light/masters.rcm-service-ledger`
- `light/masters.voucher-type-alter`
- `light/masters.voucher-type-create`
- `light/masters.voucher-type-manual`
- `light/order-outstanding.preclose`
- `light/order-outstanding.preclosed`
- `light/order-outstanding.purchase`
- `light/order-outstanding.sales`
- `light/order.alter`
- `light/order.purchase-order`
- `light/order.sales-order`
- `light/order.validation-error`
- `light/outstanding.loading`
- `light/outstanding.payables`
- `light/outstanding.receivables`
- `light/palette.commands`
- `light/palette.default`
- `light/palette.no-results`
- `light/palette.search`
- `light/palette.voucher`
- `light/payment.account-list`
- `light/payment.alter-cost-categories`
- `light/payment.alter-double-entry`
- `light/payment.bill-wise`
- `light/payment.cost-centres`
- `light/payment.create-ledger`
- `light/payment.default`
- `light/payment.overdraft`
- `light/payroll.attendance-autofill`
- `light/payroll.attendance-list`
- `light/payroll.attendance-refused`
- `light/payroll.attendance-voucher`
- `light/payroll.attendance`
- `light/payroll.employee-create`
- `light/payroll.employee-list`
- `light/payroll.employee-multi-create`
- `light/payroll.employee-refused`
- `light/payroll.employee-under-create`
- `light/payroll.features-refused`
- `light/payroll.features`
- `light/payroll.form138-refused`
- `light/payroll.form138-written`
- `light/payroll.form138`
- `light/payroll.group-create`
- `light/payroll.group-multi-create`
- `light/payroll.income-tax`
- `light/payroll.master-in-use`
- `light/payroll.masters`
- `light/payroll.multi-create-refused`
- `light/payroll.not-maintained`
- `light/payroll.not-set`
- `light/payroll.pay-head-attendance`
- `light/payroll.pay-head-computed`
- `light/payroll.pay-head-list`
- `light/payroll.pay-head-pt`
- `light/payroll.pay-head-refused`
- `light/payroll.pay-sheet`
- `light/payroll.pay-slip`
- `light/payroll.pick-employee`
- `light/payroll.pick-month`
- `light/payroll.process-dates`
- `light/payroll.process`
- `light/payroll.salary-challan`
- `light/payroll.salary-copy`
- `light/payroll.salary-edit`
- `light/payroll.salary-list`
- `light/payroll.salary-refused`
- `light/payroll.salary-tax-pay-loading`
- `light/payroll.salary-tax-pay-no-mode`
- `light/payroll.salary-tax-pay`
- `light/payroll.settings-new`
- `light/payroll.settings-view`
- `light/payroll.settings`
- `light/payroll.statutory-off`
- `light/payroll.statutory`
- `light/payroll.type-create`
- `light/payroll.unit-create`
- `light/payroll.voucher-alter`
- `light/physical-stock.alter`
- `light/physical-stock.batch`
- `light/physical-stock.counted`
- `light/physical-stock.default`
- `light/physical-stock.manual-override`
- `light/physical-stock.multi-user`
- `light/physical-stock.validation-error`
- `light/price-list.default`
- `light/price-list.new-level`
- `light/price-list.validation-error`
- `light/profit-and-loss.auto-column`
- `light/profit-and-loss.default`
- `light/profit-and-loss.detailed`
- `light/profit-and-loss.loading`
- `light/profit-and-loss.monthly-unsupported`
- `light/profit-and-loss.print-busy`
- `light/profit-and-loss.print-config`
- `light/profit-and-loss.print-failed`
- `light/profit-and-loss.print-preview`
- `light/profit-and-loss.print-range-error`
- `light/profit-and-loss.print-saved`
- `light/profit-and-loss.print-sent`
- `light/profit-and-loss.provisional`
- `light/purchase.default`
- `light/purchase.no-gst`
- `light/purchase.reverse-charge-f12-no`
- `light/purchase.reverse-charge-f12-yes`
- `light/purchase.reverse-charge-item`
- `light/purchase.reverse-charge-no-date`
- `light/purchase.reverse-charge`
- `light/purchase.validation-error`
- `light/ratio-analysis.default`
- `light/receipt.alter-reconciled`
- `light/receipt.default`
- `light/review.default`
- `light/review.empty`
- `light/sales-invoice.against-order`
- `light/sales-invoice.alter-cash`
- `light/sales-invoice.alter-forex`
- `light/sales-invoice.alter`
- `light/sales-invoice.as-voucher-cost-centres`
- `light/sales-invoice.as-voucher`
- `light/sales-invoice.b2c`
- `light/sales-invoice.batch-allocation`
- `light/sales-invoice.cost-category-pick`
- `light/sales-invoice.cost-centres`
- `light/sales-invoice.create-item`
- `light/sales-invoice.default`
- `light/sales-invoice.einvoice-not-ready`
- `light/sales-invoice.export-port-error`
- `light/sales-invoice.export`
- `light/sales-invoice.forex-bills`
- `light/sales-invoice.godown-allocation`
- `light/sales-invoice.gst-inter-state`
- `light/sales-invoice.item-list`
- `light/sales-invoice.loading`
- `light/sales-invoice.manual-override`
- `light/sales-invoice.mode-list`
- `light/sales-invoice.multi-user`
- `light/sales-invoice.no-gst-as-voucher`
- `light/sales-invoice.no-gst`
- `light/sales-invoice.period-locked`
- `light/sales-invoice.price-level`
- `light/sales-invoice.print-forex`
- `light/sales-invoice.print-preview`
- `light/sales-invoice.save-confirm`
- `light/sales-invoice.saved`
- `light/sales-invoice.tcs`
- `light/sales-invoice.tracking`
- `light/sales-invoice.validation-error`
- `light/security.change-password`
- `light/security.encrypt`
- `light/security.encrypted`
- `light/security.level`
- `light/security.off-confirm`
- `light/security.off`
- `light/security.recover`
- `light/security.recovery-key`
- `light/security.sign-in-wrong`
- `light/security.sign-in`
- `light/security.unlock-wrong`
- `light/security.unlock`
- `light/security.user-alter`
- `light/security.user-new`
- `light/security.users`
- `light/security.vault-password`
- `light/setup.backup`
- `light/setup.company-composition`
- `light/setup.company-new`
- `light/setup.company-state-list`
- `light/setup.company`
- `light/setup.done`
- `light/setup.features`
- `light/setup.gstin-error`
- `light/setup.keyboard`
- `light/setup.new-tab`
- `light/setup.rail`
- `light/setup.welcome`
- `light/small.balance-sheet.default`
- `light/small.home.default`
- `light/small.sales-invoice.default`
- `light/start.opening`
- `light/start.recent`
- `light/start.switch-empty`
- `light/start.switch`
- `light/stock-journal.alter-alloc-rate`
- `light/stock-journal.alter-godowns`
- `light/stock-journal.alter-mfg-additional`
- `light/stock-journal.alter-mfg`
- `light/stock-journal.alter`
- `light/stock-journal.batch`
- `light/stock-journal.default`
- `light/stock-journal.manual-override`
- `light/stock-journal.manufacture-unsupported`
- `light/stock-journal.manufacture`
- `light/stock-journal.multi-user`
- `light/stock-journal.production`
- `light/stock-journal.transfer`
- `light/stock-journal.validation-error`
- `light/stock-note.against-order`
- `light/stock-note.alter`
- `light/stock-note.batch-new`
- `light/stock-note.batch`
- `light/stock-note.delivery-note`
- `light/stock-note.manual-override`
- `light/stock-note.multi-user`
- `light/stock-note.order-nos`
- `light/stock-note.preclose`
- `light/stock-note.receipt-note`
- `light/stock-note.rejection-in`
- `light/stock-note.rejection-out`
- `light/stock-note.validation-error`
- `light/stock-summary.default`
- `light/stock-summary.loading`
- `light/stock-summary.provisional`
- `light/tds.challan-reconcile`
- `light/tds.challans`
- `light/tds.details`
- `light/tds.loading`
- `light/tds.not-enabled`
- `light/tds.outstandings`
- `light/tds.payment-no-mode`
- `light/tds.payment`
- `light/tds.return-abroad`
- `light/tds.return`
- `light/tds.role`
- `light/tds.statement-27q`
- `light/tds.statement-abroad`
- `light/tds.statement-refused`
- `light/tds.statement-written`
- `light/tds.statement`
- `light/tds.tcs-details`
- `light/tds.tcs-role`
- `light/trial-balance.auto-column`
- `light/trial-balance.daily`
- `light/trial-balance.default`
- `light/trial-balance.loading`
- `light/trial-balance.monthly`
- `light/voucher-type-pick.other`
- `light/voucher-type-pick.sales`
- `light/wide.balance-sheet.default`
- `light/wide.home.default`
- `light/wide.sales-invoice.default`

