# App against mock

1679 app captures are paired with a mock capture of the same theme and state id. SSIM is 1 for identical images; lower is a bigger difference, and the list runs worst first.

| Theme | State | SSIM |
| --- | --- | --- |
| hc | small.home.default | 0.3915 |
| hc | small.balance-sheet.default | 0.4105 |
| hc | small.sales-invoice.default | 0.4132 |
| hc | import.file-overwritten | 0.4178 |
| hc | balance-sheet.monthly | 0.4193 |
| hc | import.file-backed-up | 0.4207 |
| hc | hi.import.file-overwritten | 0.4291 |
| hc | import.file-imported | 0.4292 |
| hc | import.file-transactions | 0.4355 |
| hc | import.file-error | 0.4372 |
| hc | hi.import.file-imported | 0.4395 |
| hc | import.file-missing-choice | 0.4410 |
| hc | hi.import.file-backed-up | 0.4534 |
| hc | import.file-masters | 0.4565 |
| hc | hi.import.file-transactions | 0.4566 |
| hc | trial-balance.monthly | 0.4606 |
| hc | tds.statement-refused | 0.4616 |
| hc | profit-and-loss.print-config | 0.4672 |
| hc | hi.import.file-masters | 0.4716 |
| hc | sales-invoice.save-confirm | 0.4756 |
| hc | tds.statement-written | 0.4759 |
| hc | hi.import.file-error | 0.4783 |
| hc | profit-and-loss.provisional | 0.4789 |
| hc | audit.default | 0.4800 |
| dark | profit-and-loss.print-config | 0.4867 |
| hc | tds.statement | 0.4868 |
| hc | hi.import.file-missing-choice | 0.4876 |
| hc | bank.ai-suggestions | 0.4883 |
| hc | day-book.month | 0.4884 |
| hc | payroll.pay-head-list | 0.4900 |
| hc | balance-sheet.provisional | 0.4929 |
| hc | trial-balance.daily | 0.4930 |
| light | balance-sheet.monthly | 0.4945 |
| hc | import.checked-clean | 0.4958 |
| hc | bank.default | 0.4982 |
| hc | bank.offline-ai | 0.4982 |
| hc | ratio-analysis.default | 0.4984 |
| hc | import.checked | 0.5016 |
| hc | backup.restore-refused | 0.5025 |
| hc | einvoice.exported-cancel | 0.5037 |
| hc | profit-and-loss.detailed | 0.5045 |
| hc | day-book.type-list | 0.5082 |
| hc | masters.loading | 0.5085 |
| hc | einvoice.exported | 0.5086 |
| hc | ai.ai-settings.local-downloading | 0.5113 |
| hc | ai.ai-settings.local-ready | 0.5123 |
| hc | sales-invoice.price-level | 0.5130 |
| hc | sales-invoice.gstin-choose | 0.5143 |
| hc | import.failed | 0.5146 |
| hc | backup.updates-file-differs | 0.5156 |
| light | small.sales-invoice.default | 0.5159 |
| hc | backup.updates-file-matches | 0.5159 |
| hc | bank.in-books | 0.5164 |
| hc | import.no-company | 0.5167 |
| hc | hi.bank.default | 0.5169 |
| dark | balance-sheet.monthly | 0.5170 |
| hc | payment.alter-double-entry | 0.5209 |
| hc | einvoice.export | 0.5215 |
| hc | import.refused | 0.5228 |
| hc | sales-invoice.gstin-chosen | 0.5229 |
| hc | gst.unpaid-bills-no-filing | 0.5230 |
| hc | sales-invoice.forex-bills | 0.5231 |
| hc | bank.rule-voucher | 0.5236 |
| hc | trial-balance.default | 0.5255 |
| dark | small.home.default | 0.5281 |
| hc | tds.statement-abroad | 0.5293 |
| hc | backup.restored | 0.5297 |
| dark | small.sales-invoice.default | 0.5297 |
| hc | bank.create-voucher | 0.5299 |
| hc | bank.rules | 0.5303 |
| hc | home.nudge-open | 0.5305 |
| hc | balance-sheet.detailed | 0.5321 |
| hc | tds.statement-27q | 0.5325 |
| hc | einvoice.export-cancel | 0.5336 |
| hc | backup.upgraded | 0.5345 |
| dark | profit-and-loss.print-range-error | 0.5358 |
| hc | einvoice.bulk-imported | 0.5360 |
| hc | ai.review.default | 0.5360 |
| hc | sales-invoice.godown-allocation | 0.5367 |
| hc | gst.gstr3b | 0.5374 |
| hc | import.pulled-again | 0.5378 |
| hc | trial-balance.auto-column | 0.5396 |
| hc | sales-invoice.batch-allocation | 0.5404 |
| hc | profit-and-loss.print-range-error | 0.5416 |
| hc | sales-invoice.as-voucher | 0.5416 |
| dark | profit-and-loss.print-preview | 0.5431 |
| hc | ai.purchase-bill.needs-review | 0.5431 |
| hc | sales-invoice.tracking | 0.5449 |
| light | small.balance-sheet.default | 0.5464 |
| hc | ai.ai-settings.local-download-failed | 0.5466 |
| dark | receipt.alter-reconciled | 0.5470 |
| light | small.home.default | 0.5477 |
| hc | sales-invoice.against-order | 0.5487 |
| hc | budget-columns.as-at-group | 0.5488 |
| hc | payroll.salary-refused | 0.5491 |
| hc | import.imported | 0.5499 |
| hc | profit-and-loss.print-preview | 0.5506 |
| hc | party-docs.done | 0.5519 |
| hc | profit-and-loss.auto-column | 0.5529 |
| hc | balance-sheet.voucher-irn-recorded | 0.5532 |
| hc | balance-sheet.loading | 0.5535 |
| hc | balance-sheet.voucher-irn-refused | 0.5555 |
| dark | import.file-transactions | 0.5556 |
| hc | balance-sheet.voucher-irn-mismatch | 0.5558 |
| hc | balance-sheet.auto-column | 0.5560 |
| hc | gst.unpaid-bills-due | 0.5570 |
| hc | sales-invoice.einvoice-not-ready | 0.5573 |
| hc | payroll.form138-refused | 0.5574 |
| hc | sales-invoice.alter-forex | 0.5578 |
| hc | gst.unpaid-bills | 0.5580 |
| dark | import.file-masters | 0.5582 |
| hc | budget-columns.as-at | 0.5584 |
| hc | budget-columns.trial-balance | 0.5586 |
| hc | sales-invoice.manual-override | 0.5589 |
| hc | gst-registrations.added | 0.5594 |
| hc | gst-registrations.counted | 0.5610 |
| light | trial-balance.daily | 0.5619 |
| hc | backup.backed-up | 0.5625 |
| light | import.file-transactions | 0.5633 |
| hc | sales-invoice.cost-centres | 0.5634 |
| hc | stock-summary.provisional | 0.5642 |
| light | import.file-masters | 0.5654 |
| hc | balance-sheet.voucher-irn-type | 0.5656 |
| hc | backup.updates-available | 0.5656 |
| hc | ai.purchase-bill.reading | 0.5660 |
| hc | ai.quick-entry.proposal | 0.5661 |
| hc | balance-sheet.ledger-daily | 0.5664 |
| hc | balance-sheet.ledger-daily-highlow | 0.5664 |
| hc | backup.restore | 0.5673 |
| dark | small.balance-sheet.default | 0.5673 |
| hc | balance-sheet.ledger-daily-configure | 0.5674 |
| hc | receipt.alter-reconciled | 0.5688 |
| hc | payment.alter-cost-categories | 0.5698 |
| hc | home.host-lost | 0.5701 |
| hc | profit-and-loss.print-failed | 0.5704 |
| hc | balance-sheet.voucher-einvoice-exported | 0.5705 |
| dark | hi.import.file-transactions | 0.5705 |
| hc | sales-invoice.as-voucher-cost-centres | 0.5707 |
| hc | home.new-tab | 0.5711 |
| hc | import.check-failed | 0.5720 |
| hc | masters.ledgers | 0.5721 |
| hc | ai.ai-settings.cloud | 0.5721 |
| hc | profit-and-loss.print-busy | 0.5725 |
| hc | ai.quick-entry.rejected | 0.5726 |
| hc | import.default | 0.5729 |
| dark | import.file-backed-up | 0.5739 |
| dark | tds.statement-refused | 0.5741 |
| dark | tds.statement-written | 0.5742 |
| light | import.file-error | 0.5743 |
| light | payroll.pay-head-list | 0.5743 |
| hc | import.port-error | 0.5743 |
| hc | balance-sheet.default | 0.5753 |
| hc | ai.purchase-bill.ledger-lines | 0.5756 |
| dark | import.file-overwritten | 0.5758 |
| hc | import.validation-error | 0.5759 |
| hc | home.gst-unsupported | 0.5759 |
| hc | profit-and-loss.print-saved | 0.5761 |
| hc | balance-sheet.voucher-irn-cancel | 0.5763 |
| hc | backup.restore-encrypted | 0.5769 |
| hc | sales-invoice.alter-cash | 0.5770 |
| hc | sales-invoice.tcs | 0.5774 |
| hc | outstanding.receivables | 0.5775 |
| dark | import.checked-clean | 0.5775 |
| dark | import.checked | 0.5778 |
| hc | payroll.form138 | 0.5779 |
| hc | ai.ai-settings.local | 0.5781 |
| light | trial-balance.monthly | 0.5782 |
| light | import.file-overwritten | 0.5782 |
| light | hi.import.file-transactions | 0.5783 |
| light | import.checked-clean | 0.5785 |
| light | audit.default | 0.5795 |
| dark | import.file-error | 0.5795 |
| hc | party-docs.wording | 0.5802 |
| hc | hi.balance-sheet.default | 0.5807 |
| hc | trial-balance.loading | 0.5809 |
| light | gst.unpaid-bills-no-filing | 0.5811 |
| hc | budget-columns.group | 0.5819 |
| hc | review.default | 0.5820 |
| hc | hi.masters.ledgers | 0.5822 |
| hc | payroll.salary-copy | 0.5825 |
| light | budget-columns.as-at-group | 0.5829 |
| hc | balance-sheet.voucher-irn-cancelled | 0.5832 |
| dark | import.print-preview | 0.5836 |
| light | import.file-backed-up | 0.5845 |
| dark | hi.import.file-masters | 0.5847 |
| light | import.checked | 0.5848 |
| hc | ai.quick-entry.accepted | 0.5850 |
| dark | tds.statement-abroad | 0.5854 |
| light | tds.statement-abroad | 0.5857 |
| hc | stock-journal.manufacture | 0.5858 |
| light | ai.review.default | 0.5859 |
| hc | balance-sheet.voucher-price-level | 0.5859 |
| light | einvoice.exported-cancel | 0.5860 |
| dark | bank.ai-suggestions | 0.5865 |
| dark | import.file-imported | 0.5869 |
| hc | purchase.validation-error | 0.5871 |
| hc | sales-invoice.item-list | 0.5877 |
| light | einvoice.bulk-imported | 0.5883 |
| hc | payroll.settings-view | 0.5887 |
| light | gst.gstr3b | 0.5892 |
| hc | payroll.salary-tax-pay | 0.5899 |
| hc | balance-sheet.voucher-ewb-cancel | 0.5902 |
| dark | ai.review.default | 0.5904 |
| hc | sales-invoice.cost-category-pick | 0.5906 |
| hc | payment.advance-tds-below | 0.5908 |
| hc | payroll.salary-tax-pay-no-mode | 0.5909 |
| hc | import.print-preview | 0.5909 |
| hc | payment.advance-tds | 0.5909 |
| light | sales-invoice.forex-bills | 0.5911 |
| hc | home.host-sign-in | 0.5913 |
| hc | bank.brs-exported | 0.5913 |
| hc | payroll.salary-edit | 0.5913 |
| light | ai.purchase-bill.needs-review | 0.5914 |
| light | payroll.salary-copy | 0.5916 |
| dark | hi.import.file-backed-up | 0.5918 |
| dark | payroll.form138-refused | 0.5919 |
| dark | gst.unpaid-bills-no-filing | 0.5921 |
| hc | balance-sheet.voucher-ewb-extend | 0.5922 |
| hc | payroll.salary-tax-pay-loading | 0.5923 |
| light | hi.import.file-masters | 0.5926 |
| dark | tds.statement | 0.5927 |
| hc | gst.gstr1-correction | 0.5928 |
| hc | bom.validation-error | 0.5930 |
| hc | backup.default | 0.5931 |
| light | import.print-preview | 0.5931 |
| hc | stock-journal.manufacture-unsupported | 0.5932 |
| hc | import.checking | 0.5941 |
| light | ratio-analysis.default | 0.5942 |
| light | payroll.salary-tax-pay | 0.5943 |
| hc | ai.ask.result | 0.5943 |
| light | import.file-imported | 0.5946 |
| light | payroll.salary-tax-pay-no-mode | 0.5948 |
| dark | trial-balance.daily | 0.5950 |
| hc | home.theme-menu | 0.5950 |
| light | einvoice.exported | 0.5953 |
| light | payroll.form138-refused | 0.5956 |
| hc | ai.quick-entry.unknown-ledger | 0.5956 |
| hc | tds.tcs-details | 0.5959 |
| dark | payroll.pay-head-list | 0.5960 |
| dark | bank.default | 0.5962 |
| dark | bank.offline-ai | 0.5962 |
| light | payroll.salary-tax-pay-loading | 0.5963 |
| light | bank.default | 0.5963 |
| light | bank.offline-ai | 0.5963 |
| light | import.file-missing-choice | 0.5965 |
| dark | ai.purchase-bill.needs-review | 0.5965 |
| hc | import.running | 0.5966 |
| hc | payment.cost-centres | 0.5969 |
| light | sales-invoice.alter-forex | 0.5972 |
| hc | balance-sheet.voucher-ewb-partb | 0.5988 |
| hc | gst-registrations.recorded | 0.5988 |
| hc | company.refused | 0.5990 |
| dark | budget-columns.as-at-group | 0.5991 |
| hc | ai.ai-settings.cloud-edit | 0.5991 |
| dark | audit.default | 0.5991 |
| hc | price-list.validation-error | 0.5992 |
| light | payroll.salary-edit | 0.5995 |
| light | payroll.form138 | 0.5997 |
| dark | gst.gstr3b | 0.5998 |
| hc | home.ai-off | 0.5999 |
| hc | home.default | 0.5999 |
| light | tds.statement-written | 0.6004 |
| light | hi.import.file-backed-up | 0.6009 |
| dark | payroll.salary-tax-pay | 0.6010 |
| hc | sales-invoice.validation-error | 0.6011 |
| light | day-book.month | 0.6016 |
| dark | payroll.salary-tax-pay-no-mode | 0.6016 |
| light | sales-invoice.price-level | 0.6018 |
| hc | payroll.form138-written | 0.6021 |
| light | tds.statement-refused | 0.6024 |
| hc | payroll.statutory | 0.6028 |
| dark | hi.import.file-overwritten | 0.6029 |
| light | balance-sheet.provisional | 0.6032 |
| dark | import.no-company | 0.6033 |
| hc | keys.standard | 0.6034 |
| hc | balance-sheet.voucher | 0.6037 |
| hc | gst.gstr1-quarterly | 0.6037 |
| dark | payroll.form138 | 0.6038 |
| dark | einvoice.exported-cancel | 0.6039 |
| light | einvoice.export-cancel | 0.6040 |
| hc | sales-invoice.period-locked | 0.6046 |
| hc | gst.gstr1 | 0.6046 |
| dark | sales-invoice.forex-bills | 0.6055 |
| dark | payroll.salary-tax-pay-loading | 0.6057 |
| light | gst.unpaid-bills-due | 0.6058 |
| hc | sales-invoice.mode-list | 0.6061 |
| hc | masters.items | 0.6062 |
| light | gst.unpaid-bills | 0.6063 |
| light | hi.import.file-overwritten | 0.6065 |
| light | masters.ledgers | 0.6065 |
| hc | sales-invoice.export-port-error | 0.6068 |
| hc | security.level | 0.6072 |
| dark | hi.import.file-imported | 0.6076 |
| dark | trial-balance.monthly | 0.6077 |
| light | einvoice.export | 0.6079 |
| hc | ca.sheet-all-companies | 0.6080 |
| light | payroll.salary-refused | 0.6081 |
| dark | sales-invoice.price-level | 0.6082 |
| hc | keys.standard-in-use | 0.6083 |
| light | sales-invoice.save-confirm | 0.6087 |
| dark | hi.import.file-error | 0.6091 |
| light | import.failed | 0.6098 |
| hc | payroll.salary-challan | 0.6098 |
| hc | audit.loading | 0.6100 |
| dark | import.failed | 0.6102 |
| light | bank.create-voucher | 0.6103 |
| light | bank.rules | 0.6106 |
| light | ai.ai-settings.local-downloading | 0.6111 |
| light | bank.ai-suggestions | 0.6113 |
| light | hi.import.file-error | 0.6117 |
| dark | einvoice.export-cancel | 0.6119 |
| dark | sales-invoice.alter-forex | 0.6121 |
| dark | gst.unpaid-bills-due | 0.6124 |
| dark | hi.bank.default | 0.6125 |
| light | ai.ai-settings.local-ready | 0.6125 |
| dark | payroll.salary-copy | 0.6126 |
| light | bank.in-books | 0.6127 |
| light | home.nudge-open | 0.6129 |
| dark | gst.unpaid-bills | 0.6129 |
| dark | import.file-missing-choice | 0.6133 |
| dark | day-book.print-preview | 0.6135 |
| light | hi.bank.default | 0.6135 |
| hc | godown-summary.detailed | 0.6141 |
| hc | keys.classic | 0.6142 |
| dark | einvoice.bulk-imported | 0.6143 |
| dark | backup.upgraded | 0.6143 |
| dark | day-book.month | 0.6147 |
| hc | profit-and-loss.loading | 0.6148 |
| light | tds.statement | 0.6148 |
| hc | ca.sheet-import | 0.6151 |
| light | hi.masters.ledgers | 0.6152 |
| dark | backup.restore-refused | 0.6152 |
| light | import.pulled-again | 0.6153 |
| hc | masters.no-match | 0.6154 |
| dark | bank.in-books | 0.6160 |
| light | hi.import.file-imported | 0.6165 |
| dark | import.refused | 0.6165 |
| dark | payroll.salary-refused | 0.6166 |
| light | import.refused | 0.6166 |
| hc | hi.gst.gstr1 | 0.6166 |
| hc | backup.weekly-days | 0.6176 |
| hc | tds.tcs-role | 0.6177 |
| dark | einvoice.exported | 0.6179 |
| light | gst-registrations.counted | 0.6180 |
| light | ai.purchase-bill.ledger-lines | 0.6183 |
| dark | einvoice.export | 0.6187 |
| dark | import.pulled-again | 0.6191 |
| dark | bank.rules | 0.6192 |
| light | import.no-company | 0.6192 |
| light | sales-invoice.gstin-chosen | 0.6200 |
| dark | payroll.salary-edit | 0.6203 |
| light | backup.updates-file-matches | 0.6203 |
| hc | day-book.print-preview | 0.6206 |
| hc | sales-invoice.gst-inter-state | 0.6208 |
| light | ai.ai-settings.local | 0.6208 |
| hc | sales-invoice.alter | 0.6212 |
| hc | einvoice.default | 0.6214 |
| hc | balance-sheet.voucher-audit-loading | 0.6215 |
| hc | stock-summary.default | 0.6219 |
| dark | ai.ai-settings.local-downloading | 0.6219 |
| light | sales-invoice.einvoice-not-ready | 0.6220 |
| dark | sales-invoice.save-confirm | 0.6220 |
| dark | sales-invoice.print-preview | 0.6221 |
| light | budget-columns.as-at | 0.6221 |
| light | balance-sheet.detailed | 0.6222 |
| dark | sales-invoice.godown-allocation | 0.6223 |
| light | budget-columns.trial-balance | 0.6223 |
| hc | profit-and-loss.default | 0.6225 |
| dark | ratio-analysis.default | 0.6228 |
| hc | home.auditor | 0.6230 |
| dark | home.nudge-open | 0.6232 |
| light | budget-columns.group | 0.6232 |
| dark | ai.ai-settings.local-ready | 0.6233 |
| hc | payroll.income-tax | 0.6234 |
| light | sales-invoice.gstin-choose | 0.6236 |
| hc | ca.sheet-stock-items | 0.6239 |
| hc | ca.export | 0.6244 |
| light | ai.ai-settings.local-download-failed | 0.6244 |
| hc | bank.brs | 0.6245 |
| hc | backup.monthly-dates | 0.6248 |
| dark | sales-invoice.batch-allocation | 0.6250 |
| dark | bank.create-voucher | 0.6251 |
| hc | stock-summary.loading | 0.6251 |
| light | sales-invoice.tracking | 0.6252 |
| hc | sales-invoice.print-preview | 0.6252 |
| hc | sales-invoice.multi-user | 0.6253 |
| light | sales-invoice.godown-allocation | 0.6254 |
| dark | ai.purchase-bill.ledger-lines | 0.6254 |
| dark | tds.statement-27q | 0.6255 |
| light | profit-and-loss.provisional | 0.6258 |
| light | sales-invoice.manual-override | 0.6259 |
| light | trial-balance.auto-column | 0.6259 |
| hc | gst.recon-explain | 0.6266 |
| hc | hi.sales-invoice.default | 0.6268 |
| hc | sales-invoice.default | 0.6268 |
| dark | party-docs.wording | 0.6268 |
| hc | payroll.pay-head-pt | 0.6271 |
| light | backup.restore | 0.6271 |
| light | sales-invoice.batch-allocation | 0.6272 |
| light | sales-invoice.cost-centres | 0.6274 |
| light | sales-invoice.as-voucher | 0.6275 |
| hc | hi.home.default | 0.6275 |
| light | payroll.salary-challan | 0.6278 |
| light | sales-invoice.period-locked | 0.6279 |
| light | bank.rule-voucher | 0.6279 |
| light | tds.statement-27q | 0.6280 |
| hc | outstanding.loading | 0.6282 |
| dark | gst-registrations.counted | 0.6292 |
| dark | backup.restore | 0.6293 |
| dark | backup.restored | 0.6295 |
| dark | sales-invoice.cost-centres | 0.6297 |
| dark | ai.quick-entry.proposal | 0.6298 |
| hc | balance-sheet.ledger-monthly-auto-column | 0.6298 |
| light | backup.updates-file-differs | 0.6300 |
| dark | balance-sheet.provisional | 0.6302 |
| dark | bank.rule-voucher | 0.6306 |
| light | ai.ai-settings.cloud | 0.6311 |
| hc | hi.sales-invoice.print-preview | 0.6311 |
| light | sales-invoice.against-order | 0.6313 |
| dark | hi.sales-invoice.print-preview | 0.6314 |
| light | backup.upgraded | 0.6315 |
| hc | payment.overdraft | 0.6315 |
| dark | payroll.salary-challan | 0.6317 |
| light | hi.import.file-missing-choice | 0.6318 |
| light | party-docs.wording | 0.6318 |
| hc | party-docs.statement | 0.6322 |
| light | ai.quick-entry.rejected | 0.6325 |
| hc | payroll.pay-head-attendance | 0.6327 |
| light | backup.restore-refused | 0.6329 |
| light | ai.quick-entry.proposal | 0.6329 |
| hc | outstanding.payables | 0.6331 |
| dark | ai.quick-entry.rejected | 0.6332 |
| hc | stock-journal.alter-mfg-additional | 0.6335 |
| dark | import.default | 0.6341 |
| dark | ai.ai-settings.local | 0.6341 |
| light | import.default | 0.6344 |
| light | sales-invoice.item-list | 0.6345 |
| dark | profit-and-loss.provisional | 0.6346 |
| dark | import.imported | 0.6346 |
| hc | receipt.default | 0.6348 |
| light | sales-invoice.validation-error | 0.6351 |
| light | review.default | 0.6351 |
| dark | sales-invoice.tracking | 0.6351 |
| hc | payment.bill-wise | 0.6353 |
| dark | ai.ai-settings.cloud | 0.6354 |
| dark | backup.updates-file-matches | 0.6357 |
| hc | balance-sheet.ledger-monthly | 0.6361 |
| dark | review.default | 0.6364 |
| light | day-book.type-list | 0.6365 |
| light | sales-invoice.multi-user | 0.6366 |
| light | balance-sheet.ledger-daily | 0.6368 |
| light | balance-sheet.ledger-daily-highlow | 0.6368 |
| dark | masters.ledgers | 0.6370 |
| dark | ai.ai-settings.local-download-failed | 0.6372 |
| hc | ca.sheet-delete-template | 0.6374 |
| light | balance-sheet.voucher-irn-recorded | 0.6377 |
| hc | company.details | 0.6378 |
| light | sales-invoice.default | 0.6380 |
| dark | payroll.form138-written | 0.6382 |
| light | hi.sales-invoice.default | 0.6390 |
| dark | sales-invoice.against-order | 0.6391 |
| light | import.imported | 0.6392 |
| hc | company.changed | 0.6392 |
| hc | payment.gstin-choose | 0.6393 |
| hc | stock-journal.alter | 0.6394 |
| dark | import.check-failed | 0.6395 |
| light | profit-and-loss.print-busy | 0.6396 |
| dark | sales-invoice.gstin-chosen | 0.6396 |
| dark | budget-columns.group | 0.6396 |
| dark | sales-invoice.einvoice-not-ready | 0.6396 |
| light | profit-and-loss.print-range-error | 0.6396 |
| dark | backup.restore-encrypted | 0.6397 |
| dark | sales-invoice.item-list | 0.6400 |
| dark | sales-invoice.as-voucher | 0.6401 |
| light | backup.restored | 0.6404 |
| light | sales-invoice.alter-cash | 0.6406 |
| light | import.check-failed | 0.6406 |
| dark | budget-columns.as-at | 0.6409 |
| dark | budget-columns.trial-balance | 0.6411 |
| light | balance-sheet.voucher-irn-mismatch | 0.6414 |
| dark | backup.updates-file-differs | 0.6417 |
| hc | home.adjust-rule | 0.6423 |
| light | sales-invoice.gst-inter-state | 0.6424 |
| hc | stock-journal.alter-mfg | 0.6424 |
| light | payroll.form138-written | 0.6429 |
| light | tds.tcs-details | 0.6431 |
| dark | hi.import.file-missing-choice | 0.6431 |
| hc | credit-note.validation-error | 0.6433 |
| light | profit-and-loss.print-config | 0.6441 |
| dark | sales-invoice.gstin-choose | 0.6442 |
| light | home.host-lost | 0.6447 |
| dark | sales-invoice.validation-error | 0.6449 |
| light | backup.restore-encrypted | 0.6450 |
| hc | debit-note.validation-error | 0.6451 |
| dark | day-book.type-list | 0.6454 |
| dark | home.host-lost | 0.6454 |
| dark | ai.ai-settings.cloud-edit | 0.6455 |
| dark | payroll.income-tax | 0.6456 |
| hc | sales-invoice.export | 0.6458 |
| dark | hi.masters.ledgers | 0.6459 |
| hc | stock-journal.validation-error | 0.6459 |
| hc | tds.details | 0.6460 |
| hc | balance-sheet.group-monthly | 0.6461 |
| dark | sales-invoice.manual-override | 0.6462 |
| light | profit-and-loss.print-preview | 0.6463 |
| hc | masters.item-standard-price | 0.6464 |
| dark | balance-sheet.ledger-daily | 0.6465 |
| dark | balance-sheet.ledger-daily-highlow | 0.6465 |
| light | balance-sheet.ledger-daily-configure | 0.6469 |
| light | sales-invoice.cost-category-pick | 0.6470 |
| dark | sales-invoice.period-locked | 0.6471 |
| light | sales-invoice.mode-list | 0.6471 |
| hc | tds.loading | 0.6474 |
| light | trial-balance.default | 0.6475 |
| dark | backup.backed-up | 0.6478 |
| hc | journal.alter-tds | 0.6484 |
| light | payroll.income-tax | 0.6486 |
| light | gst-registrations.added | 0.6488 |
| hc | einvoice.settings | 0.6488 |
| light | backup.default | 0.6488 |
| hc | sales-invoice.export-service | 0.6492 |
| hc | stock-journal.transfer | 0.6495 |
| dark | sales-invoice.mode-list | 0.6496 |
| light | sales-invoice.alter | 0.6496 |
| dark | sales-invoice.cost-category-pick | 0.6496 |
| dark | trial-balance.auto-column | 0.6497 |
| light | balance-sheet.voucher-irn-type | 0.6497 |
| hc | tds.details-government | 0.6499 |
| light | balance-sheet.voucher-ewb-cancel | 0.6499 |
| light | ai.ask.result | 0.6505 |
| light | ai.ai-settings.cloud-edit | 0.6506 |
| hc | balance-sheet.group-auto-column | 0.6510 |
| dark | ai.ask.result | 0.6512 |
| light | home.new-tab | 0.6514 |
| dark | sales-invoice.alter-cash | 0.6515 |
| light | backup.updates-available | 0.6515 |
| hc | purchase.reverse-charge-item | 0.6518 |
| dark | party-docs.done | 0.6518 |
| dark | backup.default | 0.6519 |
| hc | security.off-confirm | 0.6519 |
| dark | import.port-error | 0.6519 |
| hc | sales-invoice.b2c | 0.6521 |
| dark | bank.brs-exported | 0.6523 |
| light | party-docs.done | 0.6523 |
| light | payroll.statutory | 0.6527 |
| light | sales-invoice.print-preview | 0.6529 |
| dark | home.new-tab | 0.6529 |
| light | sales-invoice.tcs | 0.6532 |
| hc | ai.purchase-bill.cloud-reading | 0.6533 |
| hc | start.opening | 0.6536 |
| light | bank.brs-exported | 0.6539 |
| dark | balance-sheet.voucher-irn-recorded | 0.6540 |
| light | import.port-error | 0.6542 |
| dark | import.validation-error | 0.6543 |
| hc | balance-sheet.ledger | 0.6546 |
| hc | stock-journal.production | 0.6548 |
| dark | balance-sheet.voucher-irn-mismatch | 0.6548 |
| hc | palette.search | 0.6555 |
| light | hi.sales-invoice.print-preview | 0.6556 |
| dark | home.gst-unsupported | 0.6557 |
| light | payment.alter-cost-categories | 0.6560 |
| dark | balance-sheet.ledger-daily-configure | 0.6563 |
| hc | journal.tds | 0.6563 |
| light | import.validation-error | 0.6564 |
| light | profit-and-loss.detailed | 0.6565 |
| light | home.theme-menu | 0.6565 |
| dark | sales-invoice.multi-user | 0.6565 |
| hc | stock-journal.manual-override | 0.6568 |
| dark | gst-registrations.added | 0.6569 |
| hc | import.wizard-pull-cancelling | 0.6570 |
| dark | payroll.statutory | 0.6572 |
| hc | purchase.default | 0.6575 |
| dark | sales-invoice.default | 0.6579 |
| hc | import.wizard-pulling | 0.6580 |
| light | receipt.alter-reconciled | 0.6582 |
| light | einvoice.default | 0.6584 |
| light | tds.tcs-role | 0.6585 |
| dark | hi.sales-invoice.default | 0.6588 |
| hc | palette.voucher | 0.6589 |
| dark | profit-and-loss.print-busy | 0.6591 |
| dark | home.theme-menu | 0.6595 |
| light | backup.backed-up | 0.6595 |
| dark | balance-sheet.voucher-ewb-cancel | 0.6595 |
| hc | journal.tds-abroad | 0.6596 |
| hc | journal.print-preview | 0.6599 |
| light | profit-and-loss.print-sent | 0.6601 |
| dark | balance-sheet.detailed | 0.6602 |
| dark | tds.tcs-role | 0.6602 |
| hc | sales-invoice.loading | 0.6605 |
| light | balance-sheet.auto-column | 0.6606 |
| light | home.gst-unsupported | 0.6607 |
| light | sales-invoice.as-voucher-cost-centres | 0.6607 |
| dark | ai.purchase-bill.reading | 0.6610 |
| light | payment.advance-tds-below | 0.6610 |
| light | payment.advance-tds | 0.6610 |
| hc | payroll.employee-multi-create | 0.6611 |
| light | balance-sheet.voucher-irn-refused | 0.6611 |
| hc | bom.default | 0.6612 |
| light | keys.standard | 0.6613 |
| dark | tds.tcs-details | 0.6614 |
| dark | sales-invoice.as-voucher-cost-centres | 0.6617 |
| dark | balance-sheet.voucher-irn-type | 0.6617 |
| light | balance-sheet.voucher-irn-cancel | 0.6619 |
| light | home.ai-off | 0.6621 |
| light | home.default | 0.6621 |
| light | balance-sheet.voucher-einvoice-exported | 0.6622 |
| hc | payroll.pay-head-refused | 0.6629 |
| dark | backup.updates-available | 0.6629 |
| light | home.host-sign-in | 0.6630 |
| light | gst.recon-explain | 0.6631 |
| hc | price-list.default | 0.6631 |
| light | profit-and-loss.print-failed | 0.6631 |
| light | outstanding.receivables | 0.6632 |
| hc | palette.no-results | 0.6632 |
| dark | sales-invoice.gst-inter-state | 0.6634 |
| dark | journal.print-preview | 0.6634 |
| dark | payment.alter-cost-categories | 0.6635 |
| dark | home.host-sign-in | 0.6638 |
| dark | sales-invoice.tcs | 0.6639 |
| light | gst.gstr1-quarterly | 0.6644 |
| dark | keys.standard | 0.6646 |
| dark | sales-invoice.alter | 0.6650 |
| hc | stock-journal.alter-godowns | 0.6650 |
| dark | home.ai-off | 0.6650 |
| dark | home.default | 0.6650 |
| hc | stock-journal.alter-alloc-rate | 0.6651 |
| dark | backup.weekly-days | 0.6657 |
| light | keys.standard-in-use | 0.6657 |
| dark | gst.recon-explain | 0.6658 |
| light | sales-invoice.export-port-error | 0.6661 |
| dark | outstanding.receivables | 0.6662 |
| light | backup.weekly-days | 0.6663 |
| hc | party-docs.reminder | 0.6664 |
| hc | stock-note.against-order | 0.6668 |
| hc | voucher-type-pick.other | 0.6669 |
| light | import.checking | 0.6671 |
| dark | backup.monthly-dates | 0.6671 |
| light | balance-sheet.voucher-price-level | 0.6674 |
| dark | balance-sheet.voucher-irn-cancel | 0.6674 |
| hc | journal.bill-wise | 0.6675 |
| hc | funds-flow.default | 0.6676 |
| light | backup.monthly-dates | 0.6676 |
| dark | import.checking | 0.6679 |
| light | balance-sheet.voucher-irn-cancelled | 0.6680 |
| light | sales-invoice.export | 0.6681 |
| hc | cash-flow.default | 0.6681 |
| hc | home.loading | 0.6683 |
| hc | sales-invoice.saved | 0.6685 |
| light | godown-summary.detailed | 0.6689 |
| light | balance-sheet.voucher-ewb-extend | 0.6689 |
| dark | keys.standard-in-use | 0.6689 |
| dark | gst.gstr1-quarterly | 0.6691 |
| light | stock-journal.manufacture | 0.6691 |
| dark | balance-sheet.voucher-ewb-extend | 0.6694 |
| dark | ai.quick-entry.unknown-ledger | 0.6696 |
| light | import.running | 0.6698 |
| light | payroll.pay-head-attendance | 0.6700 |
| light | payment.advance-tds-gst | 0.6701 |
| light | ai.quick-entry.unknown-ledger | 0.6701 |
| hc | palette.default | 0.6702 |
| light | bank.brs | 0.6702 |
| dark | import.running | 0.6709 |
| light | sales-invoice.b2c | 0.6710 |
| light | gst.gstr1-correction | 0.6712 |
| hc | stock-note.preclose | 0.6714 |
| light | balance-sheet.voucher-ewb-partb | 0.6714 |
| light | sales-invoice.export-service | 0.6717 |
| hc | sales-invoice.no-gst-as-voucher | 0.6721 |
| dark | payment.advance-tds-below | 0.6723 |
| dark | balance-sheet.voucher-ewb-partb | 0.6723 |
| dark | payment.advance-tds | 0.6723 |
| hc | payroll.pay-head-computed | 0.6725 |
| light | tds.details | 0.6729 |
| dark | payroll.pay-head-attendance | 0.6731 |
| hc | balance-sheet.voucher-preclose | 0.6735 |
| hc | stock-note.manual-override | 0.6737 |
| dark | profit-and-loss.print-failed | 0.6743 |
| light | ca.sheet-import | 0.6745 |
| light | ca.sheet-all-companies | 0.6746 |
| light | tds.details-government | 0.6749 |
| dark | bank.brs | 0.6751 |
| light | gst.gstr1 | 0.6751 |
| hc | import.wizard-file-imported | 0.6754 |
| light | keys.classic | 0.6764 |
| dark | einvoice.default | 0.6767 |
| dark | balance-sheet.voucher-irn-refused | 0.6768 |
| light | stock-summary.provisional | 0.6775 |
| dark | balance-sheet.voucher-einvoice-exported | 0.6776 |
| dark | gst.gstr1-correction | 0.6781 |
| dark | sales-invoice.export-port-error | 0.6786 |
| dark | tds.details | 0.6787 |
| light | ca.sheet-stock-items | 0.6788 |
| dark | trial-balance.default | 0.6788 |
| hc | purchase.reverse-charge-f12-yes | 0.6788 |
| dark | profit-and-loss.detailed | 0.6792 |
| dark | keys.classic | 0.6792 |
| dark | tds.details-government | 0.6793 |
| hc | purchase.reverse-charge | 0.6795 |
| dark | tds.return | 0.6798 |
| hc | stock-note.rejection-in | 0.6799 |
| light | stock-journal.manufacture-unsupported | 0.6801 |
| dark | security.level | 0.6805 |
| hc | tds.return | 0.6810 |
| dark | gst.gstr1 | 0.6811 |
| light | payroll.pay-head-pt | 0.6813 |
| light | balance-sheet.voucher | 0.6813 |
| light | payment.cost-centres | 0.6814 |
| dark | ai.quick-entry.accepted | 0.6814 |
| light | profit-and-loss.auto-column | 0.6816 |
| hc | stock-note.validation-error | 0.6818 |
| dark | ca.sheet-stock-items | 0.6821 |
| dark | sales-invoice.export | 0.6825 |
| hc | payroll.multi-create-refused | 0.6825 |
| light | security.level | 0.6826 |
| hc | payroll.pick-employee | 0.6827 |
| dark | payment.cost-centres | 0.6828 |
| light | tds.return | 0.6828 |
| hc | stock-journal.batch | 0.6831 |
| hc | contra.alter-forex | 0.6833 |
| light | hi.gst.gstr1 | 0.6835 |
| dark | stock-journal.manufacture | 0.6836 |
| light | company.refused | 0.6838 |
| light | hi.home.default | 0.6839 |
| hc | payroll.settings-new | 0.6842 |
| light | balance-sheet.default | 0.6843 |
| light | stock-journal.alter-alloc-rate | 0.6845 |
| light | stock-journal.alter-godowns | 0.6845 |
| light | price-list.validation-error | 0.6846 |
| hc | purchase.reverse-charge-no-date | 0.6846 |
| hc | payroll.settings | 0.6848 |
| hc | tds.role-specified | 0.6848 |
| hc | payroll.employee-create | 0.6849 |
| hc | order.validation-error | 0.6851 |
| light | hi.balance-sheet.default | 0.6852 |
| light | tds.return-abroad | 0.6854 |
| dark | sales-invoice.export-service | 0.6858 |
| light | receipt.default | 0.6858 |
| hc | payroll.pay-slip | 0.6861 |
| dark | balance-sheet.auto-column | 0.6862 |
| dark | balance-sheet.voucher-price-level | 0.6863 |
| hc | sales-invoice.print-forex | 0.6865 |
| dark | ca.sheet-all-companies | 0.6868 |
| hc | gst-registrations.refused | 0.6870 |
| dark | godown-summary.detailed | 0.6870 |
| dark | stock-summary.provisional | 0.6870 |
| dark | gst-registrations.recorded | 0.6871 |
| light | gst-registrations.recorded | 0.6871 |
| light | profit-and-loss.default | 0.6871 |
| hc | payroll.attendance-refused | 0.6871 |
| hc | gst.cmp08-no-category | 0.6871 |
| light | payment.bill-wise | 0.6874 |
| light | home.adjust-rule | 0.6874 |
| dark | ca.sheet-import | 0.6875 |
| light | ai.quick-entry.accepted | 0.6875 |
| light | payroll.settings-view | 0.6875 |
| dark | balance-sheet.voucher-irn-cancelled | 0.6876 |
| hc | tds.challans | 0.6876 |
| light | party-docs.statement | 0.6879 |
| hc | stock-note.order-nos | 0.6886 |
| dark | hi.home.default | 0.6894 |
| hc | journal.forex-class | 0.6895 |
| light | home.auditor | 0.6896 |
| light | company.details | 0.6898 |
| light | ca.export | 0.6903 |
| dark | hi.gst.gstr1 | 0.6904 |
| dark | sales-invoice.b2c | 0.6905 |
| dark | company.refused | 0.6906 |
| hc | stock-journal.multi-user | 0.6906 |
| light | stock-journal.alter-mfg-additional | 0.6906 |
| hc | journal.validation-error | 0.6906 |
| dark | payroll.pay-head-pt | 0.6906 |
| light | payment.overdraft | 0.6908 |
| light | company.changed | 0.6910 |
| dark | home.auditor | 0.6913 |
| light | einvoice.settings | 0.6913 |
| light | payment.alter-double-entry | 0.6913 |
| light | stock-journal.alter-mfg | 0.6913 |
| dark | sales-invoice.print-forex | 0.6917 |
| dark | tds.return-abroad | 0.6918 |
| hc | currencies.default | 0.6921 |
| hc | stock-journal.default | 0.6921 |
| hc | sales-invoice.no-gst | 0.6925 |
| light | profit-and-loss.print-saved | 0.6928 |
| hc | journal.discard-ask | 0.6929 |
| light | stock-journal.transfer | 0.6931 |
| dark | profit-and-loss.auto-column | 0.6932 |
| hc | balance-sheet.voucher-preclosed | 0.6937 |
| hc | palette.commands | 0.6938 |
| hc | payroll.process | 0.6943 |
| hc | gst.recon-reverse-charge | 0.6945 |
| dark | ca.export | 0.6945 |
| dark | stock-journal.manufacture-unsupported | 0.6946 |
| hc | credit-note.default | 0.6946 |
| light | sales-invoice.saved | 0.6947 |
| dark | price-list.validation-error | 0.6947 |
| light | stock-journal.alter | 0.6949 |
| hc | payment.default | 0.6956 |
| dark | masters.no-match | 0.6959 |
| hc | ai.purchase-bill.cloud-send | 0.6959 |
| light | day-book.print-preview | 0.6960 |
| dark | party-docs.statement | 0.6962 |
| hc | import.wizard-reconcile | 0.6966 |
| light | stock-summary.default | 0.6968 |
| hc | day-book.cancelled | 0.6970 |
| light | bom.validation-error | 0.6973 |
| light | balance-sheet.loading | 0.6976 |
| light | stock-journal.production | 0.6979 |
| dark | ca.sheet-delete-template | 0.6986 |
| dark | company.details | 0.6989 |
| hc | journal.number-taken | 0.6993 |
| dark | payment.overdraft | 0.6995 |
| dark | company.changed | 0.6997 |
| light | balance-sheet.voucher-audit-loading | 0.7002 |
| dark | profit-and-loss.print-saved | 0.7003 |
| dark | receipt.default | 0.7009 |
| hc | purchase.reverse-charge-f12-no | 0.7011 |
| hc | stock-note.receipt-note | 0.7011 |
| dark | balance-sheet.voucher | 0.7014 |
| hc | sales-invoice.create-item | 0.7014 |
| light | stock-journal.validation-error | 0.7016 |
| light | ca.sheet-delete-template | 0.7018 |
| dark | payroll.pay-head-computed | 0.7018 |
| hc | payroll.attendance-voucher | 0.7018 |
| dark | einvoice.settings | 0.7018 |
| dark | payment.alter-double-entry | 0.7020 |
| hc | stock-note.multi-user | 0.7021 |
| light | payroll.pay-head-computed | 0.7023 |
| dark | home.adjust-rule | 0.7024 |
| hc | debit-note.default | 0.7024 |
| hc | security.encrypted | 0.7024 |
| light | masters.no-match | 0.7025 |
| light | masters.item-standard-price | 0.7026 |
| dark | payment.bill-wise | 0.7026 |
| hc | order.purchase-order | 0.7026 |
| light | cash-flow.default | 0.7029 |
| dark | profit-and-loss.default | 0.7032 |
| dark | masters.item-standard-price | 0.7034 |
| light | purchase.reverse-charge-item | 0.7036 |
| hc | stock-note.delivery-note | 0.7036 |
| hc | ai.ask.unsupported | 0.7037 |
| dark | payroll.settings-view | 0.7038 |
| hc | gst.cmp08 | 0.7038 |
| hc | order.sales-order | 0.7038 |
| hc | stock-note.rejection-out | 0.7039 |
| dark | stock-summary.default | 0.7041 |
| dark | tds.role-specified | 0.7043 |
| hc | order.alter | 0.7043 |
| light | trial-balance.loading | 0.7046 |
| hc | journal.save-ask | 0.7047 |
| hc | payroll.group-multi-create | 0.7049 |
| dark | stock-journal.alter-mfg-additional | 0.7050 |
| hc | stock-note.alter | 0.7052 |
| dark | stock-journal.alter-alloc-rate | 0.7054 |
| dark | stock-journal.alter-godowns | 0.7055 |
| light | sales-invoice.print-forex | 0.7063 |
| light | purchase.validation-error | 0.7065 |
| light | voucher-type-pick.other | 0.7065 |
| dark | bom.validation-error | 0.7066 |
| light | stock-journal.batch | 0.7069 |
| hc | balance-sheet.group | 0.7069 |
| light | payroll.settings | 0.7069 |
| light | funds-flow.default | 0.7070 |
| light | profit-and-loss.loading | 0.7071 |
| hc | payroll.employee-refused | 0.7077 |
| dark | sales-invoice.saved | 0.7088 |
| light | palette.voucher | 0.7091 |
| hc | security.users | 0.7093 |
| hc | ai.home.loading-unnamed | 0.7096 |
| dark | payroll.settings | 0.7098 |
| dark | purchase.validation-error | 0.7100 |
| hc | gst.recon | 0.7103 |
| light | palette.search | 0.7104 |
| light | payment.gstin-choose | 0.7108 |
| light | outstanding.payables | 0.7109 |
| light | purchase.default | 0.7110 |
| dark | stock-journal.alter | 0.7112 |
| light | payroll.employee-multi-create | 0.7113 |
| light | balance-sheet.ledger-monthly | 0.7114 |
| hc | currencies.alter | 0.7117 |
| dark | outstanding.payables | 0.7117 |
| light | balance-sheet.group-monthly | 0.7117 |
| dark | stock-journal.alter-mfg | 0.7122 |
| dark | payroll.employee-multi-create | 0.7123 |
| hc | currencies.rates | 0.7124 |
| light | journal.alter-tds | 0.7124 |
| hc | payroll.voucher-alter | 0.7125 |
| hc | contra.forex | 0.7131 |
| hc | payroll.master-in-use | 0.7135 |
| dark | stock-journal.transfer | 0.7141 |
| dark | tds.payment | 0.7143 |
| light | palette.no-results | 0.7147 |
| dark | purchase.reverse-charge-item | 0.7150 |
| dark | stock-journal.production | 0.7150 |
| hc | payroll.employee-list | 0.7151 |
| dark | balance-sheet.ledger-monthly | 0.7151 |
| light | balance-sheet.ledger-monthly-auto-column | 0.7155 |
| light | stock-summary.loading | 0.7157 |
| light | price-list.default | 0.7158 |
| dark | stock-journal.validation-error | 0.7159 |
| hc | currencies.new | 0.7166 |
| light | palette.default | 0.7170 |
| dark | balance-sheet.default | 0.7170 |
| hc | tds.return-abroad | 0.7172 |
| hc | tds.role | 0.7172 |
| hc | import.wizard-map | 0.7172 |
| dark | payroll.pay-head-refused | 0.7173 |
| hc | balance-sheet.ledger-quarterly-configure | 0.7175 |
| hc | physical-stock.batch | 0.7176 |
| hc | contra.default | 0.7176 |
| dark | cash-flow.default | 0.7178 |
| dark | hi.balance-sheet.default | 0.7179 |
| dark | payroll.process | 0.7179 |
| light | ai.purchase-bill.cloud-reading | 0.7181 |
| dark | balance-sheet.group-monthly | 0.7187 |
| dark | balance-sheet.ledger-monthly-auto-column | 0.7191 |
| light | payroll.pay-head-refused | 0.7192 |
| hc | journal.multi-user | 0.7192 |
| hc | ai.quick-entry.not-installed | 0.7193 |
| light | journal.tds | 0.7200 |
| dark | masters.items | 0.7200 |
| light | tds.payment | 0.7201 |
| dark | purchase.default | 0.7204 |
| hc | journal.alter | 0.7207 |
| hc | journal.default | 0.7208 |
| dark | palette.default | 0.7208 |
| hc | home.loading-unnamed | 0.7208 |
| light | payroll.process | 0.7209 |
| dark | payment.gstin-choose | 0.7211 |
| dark | funds-flow.default | 0.7212 |
| light | payroll.employee-create | 0.7213 |
| dark | balance-sheet.voucher-audit-loading | 0.7216 |
| light | security.off-confirm | 0.7220 |
| dark | stock-journal.batch | 0.7223 |
| hc | tds.payment | 0.7225 |
| dark | payroll.employee-create | 0.7227 |
| light | masters.items | 0.7227 |
| light | masters.loading | 0.7228 |
| dark | journal.alter-tds | 0.7230 |
| light | day-book.cancelled | 0.7232 |
| light | purchase.reverse-charge-f12-yes | 0.7232 |
| hc | tds.payment-no-mode | 0.7233 |
| light | sales-invoice.no-gst | 0.7233 |
| light | import.wizard-pull-cancelling | 0.7234 |
| light | import.wizard-pulling | 0.7238 |
| light | payroll.settings-new | 0.7240 |
| light | purchase.reverse-charge | 0.7242 |
| hc | currencies.ledger | 0.7242 |
| light | ai.purchase-bill.cloud-send | 0.7243 |
| hc | cheque-book.printed | 0.7244 |
| hc | import.wizard-detected | 0.7246 |
| light | payment.default | 0.7248 |
| light | journal.tds-abroad | 0.7250 |
| dark | balance-sheet.loading | 0.7250 |
| hc | payment.account-list | 0.7253 |
| light | gst.recon-reverse-charge | 0.7254 |
| dark | ai.purchase-bill.cloud-send | 0.7255 |
| hc | order-outstanding.preclose | 0.7258 |
| hc | journal.manual-override | 0.7258 |
| light | outstanding.loading | 0.7260 |
| hc | backup.loading | 0.7261 |
| dark | payroll.settings-new | 0.7261 |
| light | gst.recon | 0.7272 |
| hc | payroll.features-refused | 0.7274 |
| hc | stock-note.batch | 0.7277 |
| light | journal.bill-wise | 0.7280 |
| light | gst.cmp08-no-category | 0.7281 |
| light | payroll.pay-slip | 0.7282 |
| hc | price-list.new-level | 0.7284 |
| dark | trial-balance.loading | 0.7285 |
| light | payroll.attendance-voucher | 0.7285 |
| hc | ai.ask.failed | 0.7286 |
| dark | payroll.pay-slip | 0.7287 |
| hc | masters.overseas-party | 0.7287 |
| hc | cheque-book.removed | 0.7288 |
| dark | price-list.default | 0.7288 |
| light | debit-note.validation-error | 0.7291 |
| dark | balance-sheet.ledger | 0.7292 |
| light | credit-note.validation-error | 0.7295 |
| hc | day-book.type | 0.7301 |
| light | stock-journal.manual-override | 0.7303 |
| dark | journal.tds | 0.7306 |
| dark | security.off-confirm | 0.7306 |
| dark | gst.recon-reverse-charge | 0.7307 |
| hc | day-book.cancel-question | 0.7308 |
| dark | sales-invoice.no-gst | 0.7310 |
| light | balance-sheet.ledger | 0.7311 |
| dark | payroll.pick-employee | 0.7313 |
| light | bom.default | 0.7314 |
| dark | balance-sheet.voucher-preclose | 0.7314 |
| dark | palette.search | 0.7315 |
| light | audit.loading | 0.7315 |
| dark | import.wizard-pull-cancelling | 0.7317 |
| light | palette.commands | 0.7317 |
| hc | payroll.pick-month | 0.7318 |
| light | balance-sheet.group | 0.7319 |
| dark | day-book.cancelled | 0.7320 |
| hc | gst.recon-explain-asking | 0.7320 |
| dark | import.wizard-pulling | 0.7320 |
| dark | masters.loading | 0.7321 |
| light | payroll.pick-employee | 0.7321 |
| hc | backup.updates-failed | 0.7323 |
| dark | gst.cmp08-no-category | 0.7323 |
| hc | day-book.default | 0.7324 |
| hc | physical-stock.validation-error | 0.7326 |
| hc | balance-sheet.ledger-quarterly-total | 0.7327 |
| hc | setup.new-tab | 0.7331 |
| hc | hi.payment.account-list | 0.7332 |
| dark | palette.voucher | 0.7332 |
| dark | gst.recon | 0.7335 |
| light | balance-sheet.voucher-preclose | 0.7335 |
| hc | cheque-book.layout-form | 0.7336 |
| light | sales-invoice.no-gst-as-voucher | 0.7340 |
| dark | purchase.reverse-charge-f12-yes | 0.7342 |
| hc | balance-sheet.ledger-quarterly | 0.7342 |
| light | balance-sheet.group-auto-column | 0.7343 |
| hc | tds.challan-book-entry | 0.7344 |
| dark | payroll.attendance-voucher | 0.7345 |
| hc | masters.ledger-detail | 0.7347 |
| dark | payment.default | 0.7349 |
| dark | purchase.reverse-charge | 0.7352 |
| hc | tds.challan-reconcile | 0.7354 |
| hc | masters.voucher-type-alter | 0.7358 |
| dark | debit-note.validation-error | 0.7358 |
| dark | ai.purchase-bill.cloud-reading | 0.7359 |
| dark | credit-note.validation-error | 0.7360 |
| hc | currencies.voucher-class | 0.7363 |
| light | tds.role-specified | 0.7365 |
| dark | journal.tds-abroad | 0.7369 |
| light | day-book.type | 0.7371 |
| hc | physical-stock.manual-override | 0.7373 |
| dark | payroll.employee-refused | 0.7375 |
| dark | palette.no-results | 0.7379 |
| dark | payroll.attendance-refused | 0.7381 |
| dark | profit-and-loss.loading | 0.7386 |
| dark | payroll.multi-create-refused | 0.7387 |
| dark | tds.role | 0.7388 |
| hc | masters.deemed-export-sales-ledger | 0.7390 |
| dark | sales-invoice.no-gst-as-voucher | 0.7393 |
| dark | journal.bill-wise | 0.7394 |
| light | payroll.employee-refused | 0.7404 |
| light | payroll.multi-create-refused | 0.7406 |
| dark | party-docs.reminder | 0.7406 |
| dark | tds.payment-no-mode | 0.7406 |
| hc | budgets.removed | 0.7410 |
| hc | ai.quick-entry.read-failed | 0.7410 |
| dark | balance-sheet.group | 0.7414 |
| hc | physical-stock.alter | 0.7414 |
| light | party-docs.reminder | 0.7414 |
| dark | stock-journal.manual-override | 0.7414 |
| light | purchase.reverse-charge-no-date | 0.7415 |
| dark | voucher-type-pick.other | 0.7418 |
| hc | payroll.attendance-autofill | 0.7422 |
| dark | balance-sheet.group-auto-column | 0.7423 |
| hc | payroll.attendance | 0.7423 |
| hc | payroll.attendance-list | 0.7423 |
| hc | ask.gate-reading | 0.7428 |
| light | tds.loading | 0.7430 |
| light | ai.purchase-bill.reading | 0.7432 |
| light | security.encrypted | 0.7433 |
| light | payroll.attendance-refused | 0.7433 |
| light | payroll.pay-sheet | 0.7438 |
| hc | masters.voucher-type-create | 0.7439 |
| hc | einvoice.not-set | 0.7444 |
| hc | ai.quick-entry.loading | 0.7447 |
| hc | import.wizard-last-year | 0.7448 |
| hc | masters.export-sales-ledger | 0.7448 |
| light | tds.payment-no-mode | 0.7456 |
| hc | physical-stock.counted | 0.7458 |
| hc | day-book.delete-refused | 0.7462 |
| hc | masters.rcm-service-ledger | 0.7462 |
| dark | day-book.type | 0.7463 |
| dark | bom.default | 0.7464 |
| hc | masters.party-price-level | 0.7466 |
| hc | ai.purchase-bill.rejected | 0.7466 |
| dark | payroll.pay-sheet | 0.7471 |
| dark | currencies.alter | 0.7474 |
| hc | payroll.salary-list | 0.7476 |
| hc | contra.validation-error | 0.7477 |
| hc | security.recovery-key | 0.7481 |
| light | balance-sheet.voucher-preclosed | 0.7482 |
| hc | backup.updates-none | 0.7482 |
| hc | ai.purchase-bill.cloud-declined | 0.7482 |
| light | stock-journal.multi-user | 0.7485 |
| light | currencies.alter | 0.7487 |
| dark | currencies.rates | 0.7489 |
| hc | audit.integrity | 0.7489 |
| dark | outstanding.loading | 0.7494 |
| hc | ai.ask.idle | 0.7495 |
| light | stock-note.manual-override | 0.7497 |
| light | security.users | 0.7498 |
| light | stock-journal.default | 0.7500 |
| dark | sales-invoice.create-item | 0.7500 |
| light | currencies.rates | 0.7502 |
| hc | payroll.pay-sheet | 0.7503 |
| dark | import.wizard-reconcile | 0.7504 |
| dark | purchase.reverse-charge-no-date | 0.7504 |
| dark | stock-summary.loading | 0.7509 |
| hc | bank.import-error | 0.7510 |
| hc | payroll.process-dates | 0.7511 |
| hc | payroll.masters | 0.7511 |
| dark | audit.loading | 0.7511 |
| dark | palette.commands | 0.7513 |
| light | gst.cmp08 | 0.7514 |
| dark | stock-note.manual-override | 0.7515 |
| dark | stock-note.preclose | 0.7517 |
| light | sales-invoice.create-item | 0.7518 |
| light | order.alter | 0.7518 |
| dark | currencies.new | 0.7519 |
| dark | security.encrypted | 0.7521 |
| hc | home.empty | 0.7521 |
| dark | payroll.voucher-alter | 0.7527 |
| light | currencies.default | 0.7527 |
| light | gst.recon-explain-asking | 0.7529 |
| hc | currencies.adjust | 0.7529 |
| light | currencies.new | 0.7531 |
| dark | stock-note.against-order | 0.7532 |
| hc | currencies.bills | 0.7537 |
| light | stock-note.against-order | 0.7538 |
| dark | stock-note.rejection-in | 0.7544 |
| light | journal.manual-override | 0.7548 |
| dark | currencies.default | 0.7549 |
| light | payroll.group-multi-create | 0.7550 |
| light | stock-note.alter | 0.7551 |
| dark | balance-sheet.voucher-preclosed | 0.7551 |
| dark | gst.cmp08 | 0.7551 |
| hc | masters.create-ledger | 0.7558 |
| light | import.wizard-reconcile | 0.7561 |
| light | stock-note.rejection-in | 0.7561 |
| light | payroll.voucher-alter | 0.7561 |
| dark | payroll.group-multi-create | 0.7566 |
| light | contra.forex | 0.7570 |
| light | credit-note.default | 0.7571 |
| hc | import.wizard-file-chosen | 0.7571 |
| light | ai.ask.unsupported | 0.7573 |
| light | stock-note.preclose | 0.7574 |
| hc | import.wizard-pulled | 0.7575 |
| light | gst-registrations.refused | 0.7577 |
| hc | tds.outstandings | 0.7578 |
| dark | gst.recon-explain-asking | 0.7580 |
| dark | order.alter | 0.7581 |
| light | purchase.reverse-charge-f12-no | 0.7583 |
| dark | security.users | 0.7585 |
| dark | stock-journal.multi-user | 0.7586 |
| dark | masters.overseas-party | 0.7590 |
| light | stock-note.validation-error | 0.7591 |
| dark | tds.challan-book-entry | 0.7593 |
| dark | stock-journal.default | 0.7601 |
| dark | stock-note.alter | 0.7603 |
| hc | cost-centres.default | 0.7607 |
| dark | tds.challan-reconcile | 0.7608 |
| dark | gst-registrations.refused | 0.7608 |
| light | journal.print-preview | 0.7609 |
| hc | ai.quick-entry.idle | 0.7611 |
| light | stock-note.order-nos | 0.7611 |
| light | debit-note.default | 0.7612 |
| light | day-book.default | 0.7614 |
| dark | stock-note.validation-error | 0.7618 |
| dark | currencies.ledger | 0.7618 |
| light | ai.purchase-bill.rejected | 0.7620 |
| dark | journal.manual-override | 0.7620 |
| dark | credit-note.default | 0.7623 |
| dark | payroll.pick-month | 0.7624 |
| hc | payroll.type-create | 0.7629 |
| light | currencies.ledger | 0.7630 |
| dark | ai.ask.unsupported | 0.7631 |
| hc | gst-registrations.one | 0.7638 |
| dark | masters.deemed-export-sales-ledger | 0.7639 |
| hc | company.loading | 0.7639 |
| light | stock-note.receipt-note | 0.7641 |
| hc | godown-summary.default | 0.7641 |
| light | order.validation-error | 0.7642 |
| hc | masters.gstin-error | 0.7642 |
| dark | tds.challans | 0.7643 |
| light | payroll.pick-month | 0.7643 |
| dark | ai.purchase-bill.rejected | 0.7644 |
| hc | payroll.unit-create | 0.7644 |
| hc | tds.not-enabled | 0.7644 |
| dark | purchase.reverse-charge-f12-no | 0.7645 |
| light | order.purchase-order | 0.7646 |
| dark | stock-note.receipt-note | 0.7646 |
| hc | forex.ledger | 0.7647 |
| light | tds.challan-book-entry | 0.7648 |
| light | ai.purchase-bill.cloud-declined | 0.7648 |
| dark | order.purchase-order | 0.7651 |
| dark | stock-note.order-nos | 0.7651 |
| hc | setup.company-state-list | 0.7655 |
| light | price-list.new-level | 0.7656 |
| light | order.sales-order | 0.7657 |
| hc | budget-variance.default | 0.7659 |
| dark | stock-note.multi-user | 0.7660 |
| dark | order.sales-order | 0.7662 |
| light | payment.account-list | 0.7663 |
| dark | order.validation-error | 0.7664 |
| light | ai.quick-entry.not-installed | 0.7665 |
| dark | ai.purchase-bill.cloud-declined | 0.7665 |
| dark | contra.forex | 0.7666 |
| light | stock-note.multi-user | 0.7667 |
| light | masters.overseas-party | 0.7669 |
| light | cheque-book.layout-form | 0.7669 |
| dark | debit-note.default | 0.7671 |
| light | contra.alter-forex | 0.7672 |
| dark | stock-note.rejection-out | 0.7672 |
| dark | contra.alter-forex | 0.7673 |
| light | payroll.employee-list | 0.7674 |
| light | journal.number-taken | 0.7674 |
| dark | masters.ledger-detail | 0.7675 |
| dark | stock-note.delivery-note | 0.7675 |
| hc | stock-note.batch-new | 0.7676 |
| hc | purchase.no-gst | 0.7676 |
| dark | ai.quick-entry.not-installed | 0.7676 |
| light | stock-note.rejection-out | 0.7677 |
| light | physical-stock.batch | 0.7677 |
| light | tds.role | 0.7679 |
| light | stock-note.delivery-note | 0.7681 |
| hc | physical-stock.multi-user | 0.7681 |
| light | day-book.cancel-question | 0.7681 |
| dark | balance-sheet.ledger-quarterly-configure | 0.7682 |
| hc | cheque-book.range-form | 0.7683 |
| dark | tds.loading | 0.7686 |
| dark | payroll.employee-list | 0.7686 |
| light | stock-note.batch | 0.7690 |
| dark | currencies.voucher-class | 0.7692 |
| light | tds.challan-reconcile | 0.7693 |
| hc | physical-stock.default | 0.7696 |
| dark | payroll.attendance | 0.7700 |
| dark | payroll.attendance-list | 0.7700 |
| light | payroll.attendance | 0.7701 |
| light | payroll.attendance-list | 0.7701 |
| dark | masters.rcm-service-ledger | 0.7703 |
| light | currencies.voucher-class | 0.7712 |
| light | masters.deemed-export-sales-ledger | 0.7712 |
| dark | masters.export-sales-ledger | 0.7712 |
| dark | day-book.default | 0.7715 |
| hc | masters.create-item-batches | 0.7719 |
| light | contra.default | 0.7720 |
| dark | stock-note.batch | 0.7720 |
| dark | cheque-book.layout-form | 0.7720 |
| light | payroll.attendance-autofill | 0.7724 |
| light | cheque-book.printed | 0.7725 |
| light | journal.validation-error | 0.7727 |
| light | ai.ask.failed | 0.7728 |
| dark | payment.account-list | 0.7728 |
| dark | payroll.process-dates | 0.7731 |
| dark | price-list.new-level | 0.7733 |
| dark | balance-sheet.ledger-quarterly-total | 0.7734 |
| hc | budgets.line-form | 0.7740 |
| hc | forex.vouchers | 0.7740 |
| light | journal.save-ask | 0.7740 |
| hc | setup.features | 0.7742 |
| light | hi.payment.account-list | 0.7743 |
| light | payroll.process-dates | 0.7743 |
| dark | physical-stock.batch | 0.7746 |
| dark | journal.number-taken | 0.7748 |
| dark | cheque-book.printed | 0.7749 |
| dark | balance-sheet.ledger-quarterly | 0.7749 |
| hc | payroll.employee-under-create | 0.7749 |
| hc | payroll.group-create | 0.7751 |
| dark | payroll.attendance-autofill | 0.7752 |
| light | masters.ledger-detail | 0.7754 |
| dark | journal.forex-class | 0.7755 |
| hc | budgets.default | 0.7756 |
| dark | journal.validation-error | 0.7758 |
| light | masters.rcm-service-ledger | 0.7760 |
| light | balance-sheet.ledger-quarterly-configure | 0.7763 |
| light | stock-note.batch-new | 0.7763 |
| dark | masters.party-price-level | 0.7764 |
| dark | ai.ask.failed | 0.7765 |
| dark | contra.default | 0.7768 |
| light | tds.outstandings | 0.7770 |
| light | journal.forex-class | 0.7773 |
| hc | backup.updates-reduced-motion | 0.7774 |
| hc | backup.updates-off | 0.7777 |
| hc | forex.default | 0.7777 |
| light | day-book.delete-refused | 0.7778 |
| hc | forex.receivables | 0.7780 |
| light | tds.challans | 0.7781 |
| dark | payroll.features-refused | 0.7784 |
| light | forex.vouchers | 0.7784 |
| dark | tds.outstandings | 0.7784 |
| light | cost-centres.default | 0.7788 |
| light | balance-sheet.ledger-quarterly-total | 0.7790 |
| hc | cost-centres.ledger-breakup | 0.7790 |
| light | masters.export-sales-ledger | 0.7795 |
| light | payroll.features-refused | 0.7797 |
| hc | cash-flow.summary | 0.7800 |
| light | cheque-book.removed | 0.7801 |
| dark | journal.save-ask | 0.7804 |
| light | balance-sheet.ledger-quarterly | 0.7806 |
| dark | cheque-book.removed | 0.7806 |
| dark | hi.payment.account-list | 0.7807 |
| light | setup.new-tab | 0.7807 |
| light | ai.ask.idle | 0.7809 |
| dark | ai.quick-entry.read-failed | 0.7810 |
| light | forex.default | 0.7810 |
| hc | budgets.empty | 0.7820 |
| light | ai.quick-entry.read-failed | 0.7820 |
| dark | ai.quick-entry.loading | 0.7821 |
| hc | masters.create-item | 0.7822 |
| light | ai.quick-entry.loading | 0.7822 |
| hc | payroll.not-set | 0.7824 |
| light | physical-stock.alter | 0.7825 |
| dark | stock-note.batch-new | 0.7826 |
| light | purchase.no-gst | 0.7826 |
| hc | funds-flow.summary | 0.7830 |
| light | physical-stock.validation-error | 0.7830 |
| dark | forex.vouchers | 0.7831 |
| dark | ai.ask.idle | 0.7831 |
| light | order-outstanding.preclose | 0.7835 |
| hc | audit.unsupported | 0.7836 |
| hc | cheque-book.empty | 0.7844 |
| light | gst-registrations.one | 0.7845 |
| light | audit.integrity | 0.7846 |
| hc | cost-centres.breakup | 0.7847 |
| dark | forex.default | 0.7852 |
| light | journal.alter | 0.7852 |
| dark | backup.updates-failed | 0.7853 |
| dark | currencies.bills | 0.7853 |
| hc | payroll.features | 0.7854 |
| dark | currencies.adjust | 0.7857 |
| dark | einvoice.not-set | 0.7859 |
| dark | import.wizard-file-imported | 0.7860 |
| light | backup.updates-failed | 0.7860 |
| light | masters.voucher-type-alter | 0.7861 |
| hc | masters.items-empty | 0.7864 |
| hc | masters.empty | 0.7865 |
| light | einvoice.not-set | 0.7865 |
| dark | setup.new-tab | 0.7867 |
| light | currencies.bills | 0.7868 |
| hc | bank.empty | 0.7869 |
| light | physical-stock.counted | 0.7869 |
| dark | payroll.master-in-use | 0.7869 |
| dark | order-outstanding.preclose | 0.7871 |
| light | masters.party-price-level | 0.7876 |
| light | physical-stock.manual-override | 0.7877 |
| dark | masters.voucher-type-alter | 0.7877 |
| light | currencies.adjust | 0.7879 |
| dark | purchase.no-gst | 0.7880 |
| light | journal.multi-user | 0.7880 |
| light | payroll.type-create | 0.7881 |
| light | forex.ledger | 0.7891 |
| dark | physical-stock.alter | 0.7891 |
| hc | setup.company-composition | 0.7894 |
| light | payroll.master-in-use | 0.7894 |
| hc | cheque-book.default | 0.7894 |
| light | journal.default | 0.7895 |
| hc | lan.stop-ask | 0.7895 |
| light | setup.company-state-list | 0.7896 |
| hc | gst.recon-locked | 0.7896 |
| dark | setup.company-state-list | 0.7897 |
| light | masters.voucher-type-create | 0.7898 |
| dark | day-book.cancel-question | 0.7901 |
| light | payroll.unit-create | 0.7902 |
| dark | physical-stock.validation-error | 0.7904 |
| hc | day-book.altered-invoice | 0.7904 |
| dark | home.loading | 0.7905 |
| dark | gst-registrations.one | 0.7906 |
| dark | physical-stock.manual-override | 0.7907 |
| hc | cheque-register.default | 0.7909 |
| dark | masters.voucher-type-create | 0.7914 |
| light | payroll.salary-list | 0.7914 |
| dark | forex.ledger | 0.7915 |
| dark | payroll.salary-list | 0.7915 |
| dark | journal.multi-user | 0.7915 |
| dark | cost-centres.default | 0.7916 |
| dark | tds.not-enabled | 0.7916 |
| dark | payroll.type-create | 0.7919 |
| hc | masters.voucher-type-manual | 0.7922 |
| dark | audit.integrity | 0.7927 |
| light | cost-centres.ledger-breakup | 0.7928 |
| dark | physical-stock.counted | 0.7929 |
| light | cost-centres.breakup | 0.7930 |
| dark | journal.default | 0.7930 |
| dark | journal.alter | 0.7932 |
| dark | payroll.unit-create | 0.7938 |
| hc | day-book.empty | 0.7939 |
| dark | import.wizard-map | 0.7939 |
| hc | security.off | 0.7940 |
| light | setup.company-composition | 0.7942 |
| dark | start.opening | 0.7946 |
| light | ai.quick-entry.idle | 0.7946 |
| light | contra.validation-error | 0.7946 |
| dark | home.empty | 0.7951 |
| light | sales-invoice.loading | 0.7951 |
| hc | batch-summary.default | 0.7952 |
| hc | security.user-alter | 0.7954 |
| light | cheque-book.range-form | 0.7957 |
| dark | import.wizard-detected | 0.7960 |
| dark | setup.company-composition | 0.7961 |
| hc | setup.gstin-error | 0.7963 |
| light | backup.updates-none | 0.7964 |
| light | budgets.default | 0.7964 |
| dark | ai.quick-entry.idle | 0.7964 |
| light | budget-variance.default | 0.7965 |
| light | home.loading | 0.7966 |
| hc | start.switch | 0.7967 |
| light | batch-summary.default | 0.7971 |
| light | tds.not-enabled | 0.7977 |
| hc | security.user-new | 0.7977 |
| dark | cheque-book.range-form | 0.7979 |
| hc | import.wizard-pull-cancelled | 0.7983 |
| light | payroll.masters | 0.7983 |
| light | budgets.line-form | 0.7985 |
| dark | budget-variance.default | 0.7988 |
| dark | payroll.masters | 0.7988 |
| light | import.wizard-detected | 0.7993 |
| light | home.empty | 0.7994 |
| light | masters.gstin-error | 0.7998 |
| dark | masters.gstin-error | 0.8004 |
| light | import.wizard-map | 0.8008 |
| dark | contra.validation-error | 0.8009 |
| dark | batch-summary.default | 0.8012 |
| dark | budgets.line-form | 0.8014 |
| dark | ask.gate-reading | 0.8016 |
| hc | payroll.statutory-off | 0.8018 |
| dark | masters.create-ledger | 0.8021 |
| light | masters.create-ledger | 0.8022 |
| dark | day-book.delete-refused | 0.8023 |
| light | payroll.group-create | 0.8025 |
| dark | cost-centres.breakup | 0.8026 |
| dark | backup.updates-none | 0.8027 |
| dark | sales-invoice.loading | 0.8029 |
| hc | setup.company | 0.8031 |
| dark | cost-centres.ledger-breakup | 0.8033 |
| dark | budgets.default | 0.8034 |
| hc | gst.recon-empty | 0.8035 |
| light | payroll.employee-under-create | 0.8035 |
| dark | bank.import-error | 0.8035 |
| hc | budgets.budget-form | 0.8036 |
| light | cheque-book.default | 0.8037 |
| light | masters.create-item-batches | 0.8037 |
| dark | payroll.group-create | 0.8039 |
| light | import.wizard-file-imported | 0.8041 |
| light | ask.gate-reading | 0.8051 |
| light | physical-stock.multi-user | 0.8055 |
| dark | payroll.employee-under-create | 0.8059 |
| light | forex.receivables | 0.8062 |
| dark | import.wizard-last-year | 0.8068 |
| light | physical-stock.default | 0.8070 |
| hc | ai.purchase-bill.choose | 0.8072 |
| light | security.recovery-key | 0.8073 |
| dark | import.wizard-file-chosen | 0.8078 |
| light | godown-summary.default | 0.8081 |
| dark | forex.receivables | 0.8084 |
| dark | masters.create-item-batches | 0.8085 |
| dark | physical-stock.multi-user | 0.8086 |
| light | cheque-book.empty | 0.8086 |
| hc | ai.purchase-bill.error | 0.8088 |
| dark | budgets.removed | 0.8088 |
| dark | godown-summary.default | 0.8090 |
| light | bank.import-error | 0.8092 |
| light | setup.company | 0.8097 |
| light | journal.discard-ask | 0.8098 |
| dark | payroll.not-set | 0.8100 |
| dark | physical-stock.default | 0.8100 |
| dark | security.recovery-key | 0.8101 |
| dark | setup.company | 0.8106 |
| light | budgets.removed | 0.8108 |
| dark | cheque-book.default | 0.8111 |
| hc | profit-and-loss.monthly-unsupported | 0.8119 |
| dark | audit.unsupported | 0.8121 |
| light | payroll.features | 0.8124 |
| light | setup.features | 0.8128 |
| dark | cheque-book.empty | 0.8129 |
| light | backup.updates-reduced-motion | 0.8129 |
| light | masters.create-item | 0.8131 |
| dark | backup.updates-reduced-motion | 0.8132 |
| dark | ai.home.loading-unnamed | 0.8132 |
| light | import.wizard-last-year | 0.8132 |
| light | import.wizard-file-chosen | 0.8133 |
| light | backup.updates-off | 0.8134 |
| dark | backup.updates-off | 0.8136 |
| hc | cheque-book.print-refused | 0.8136 |
| light | funds-flow.summary | 0.8137 |
| light | day-book.altered-invoice | 0.8139 |
| light | audit.unsupported | 0.8140 |
| light | payroll.not-set | 0.8141 |
| light | ai.home.loading-unnamed | 0.8142 |
| dark | payroll.features | 0.8149 |
| hc | payment.create-ledger | 0.8149 |
| light | lan.stop-ask | 0.8150 |
| dark | gst.recon-locked | 0.8151 |
| light | bank.empty | 0.8152 |
| light | backup.loading | 0.8152 |
| hc | setup.keyboard | 0.8153 |
| dark | backup.loading | 0.8154 |
| dark | bank.empty | 0.8154 |
| light | gst.recon-locked | 0.8160 |
| hc | bank-chooser.default | 0.8162 |
| dark | journal.discard-ask | 0.8163 |
| dark | import.wizard-pulled | 0.8163 |
| dark | funds-flow.summary | 0.8170 |
| hc | security.vault-password | 0.8170 |
| hc | gst.recon-error | 0.8170 |
| dark | cash-flow.summary | 0.8171 |
| dark | masters.create-item | 0.8175 |
| dark | security.user-alter | 0.8175 |
| light | import.wizard-pulled | 0.8175 |
| light | setup.gstin-error | 0.8179 |
| dark | day-book.altered-invoice | 0.8179 |
| dark | setup.features | 0.8179 |
| light | cash-flow.summary | 0.8180 |
| hc | security.change-password | 0.8183 |
| hc | security.encrypt | 0.8184 |
| light | cheque-register.default | 0.8185 |
| dark | setup.gstin-error | 0.8188 |
| dark | cheque-register.default | 0.8189 |
| hc | gst.gstr3b-unsupported | 0.8194 |
| dark | lan.stop-ask | 0.8196 |
| dark | security.off | 0.8204 |
| light | security.off | 0.8205 |
| light | security.user-alter | 0.8213 |
| hc | setup.company-new | 0.8213 |
| light | start.opening | 0.8218 |
| dark | security.user-new | 0.8220 |
| light | budgets.empty | 0.8227 |
| dark | masters.empty | 0.8229 |
| dark | masters.items-empty | 0.8229 |
| hc | cheque-book.print-form | 0.8235 |
| dark | payroll.statutory-off | 0.8235 |
| hc | order-outstanding.preclosed | 0.8236 |
| light | start.switch | 0.8237 |
| light | security.user-new | 0.8238 |
| hc | start.recent | 0.8252 |
| dark | start.switch | 0.8252 |
| dark | budgets.empty | 0.8252 |
| light | budgets.budget-form | 0.8253 |
| hc | lan.on | 0.8257 |
| hc | security.recover | 0.8259 |
| dark | home.loading-unnamed | 0.8260 |
| light | masters.empty | 0.8265 |
| hc | import.wizard-map-refused | 0.8267 |
| light | company.loading | 0.8268 |
| hc | order-outstanding.purchase | 0.8269 |
| dark | budgets.budget-form | 0.8270 |
| light | home.loading-unnamed | 0.8272 |
| hc | lan.off | 0.8272 |
| light | masters.items-empty | 0.8272 |
| light | day-book.empty | 0.8276 |
| light | ai.purchase-bill.choose | 0.8276 |
| light | masters.voucher-type-manual | 0.8279 |
| hc | setup.welcome | 0.8280 |
| dark | day-book.empty | 0.8281 |
| dark | masters.voucher-type-manual | 0.8292 |
| dark | company.loading | 0.8298 |
| hc | order-outstanding.sales | 0.8301 |
| dark | ai.purchase-bill.choose | 0.8302 |
| light | payroll.statutory-off | 0.8308 |
| light | gst.recon-empty | 0.8316 |
| dark | gst.recon-empty | 0.8321 |
| hc | lan.on-empty | 0.8346 |
| hc | payroll.not-maintained | 0.8357 |
| hc | hi.setup.welcome | 0.8360 |
| light | cheque-book.print-refused | 0.8368 |
| dark | cheque-book.print-refused | 0.8369 |
| light | setup.company-new | 0.8382 |
| dark | setup.company-new | 0.8385 |
| light | journal.forex-class-pick | 0.8396 |
| hc | journal.forex-class-pick | 0.8403 |
| dark | security.vault-password | 0.8405 |
| dark | security.change-password | 0.8411 |
| light | security.vault-password | 0.8415 |
| dark | ai.purchase-bill.error | 0.8415 |
| dark | security.encrypt | 0.8417 |
| light | lan.on | 0.8423 |
| light | cheque-book.print-form | 0.8424 |
| light | security.change-password | 0.8425 |
| light | security.encrypt | 0.8426 |
| light | ai.purchase-bill.error | 0.8428 |
| hc | voucher-type-pick.sales | 0.8434 |
| dark | cheque-book.print-form | 0.8436 |
| light | payment.create-ledger | 0.8439 |
| dark | payment.create-ledger | 0.8441 |
| hc | review.empty | 0.8442 |
| dark | gst.recon-error | 0.8448 |
| hc | security.unlock-wrong | 0.8450 |
| light | order-outstanding.preclosed | 0.8462 |
| dark | lan.on | 0.8466 |
| dark | gst.gstr3b-unsupported | 0.8467 |
| light | gst.gstr3b-unsupported | 0.8468 |
| dark | profit-and-loss.monthly-unsupported | 0.8469 |
| dark | journal.forex-class-pick | 0.8474 |
| hc | gst.gstr1-not-loaded | 0.8476 |
| dark | order-outstanding.preclosed | 0.8477 |
| light | setup.keyboard | 0.8487 |
| hc | bills-pending.purchase | 0.8490 |
| hc | ai-settings.off | 0.8492 |
| light | setup.welcome | 0.8492 |
| light | order-outstanding.purchase | 0.8493 |
| light | gst.recon-error | 0.8497 |
| light | profit-and-loss.monthly-unsupported | 0.8497 |
| hc | gst.gstr3b-not-loaded | 0.8498 |
| light | security.recover | 0.8500 |
| hc | bills-pending.sales | 0.8501 |
| light | bank-chooser.default | 0.8501 |
| dark | setup.keyboard | 0.8505 |
| dark | import.wizard-pull-cancelled | 0.8506 |
| hc | lan.joined | 0.8507 |
| dark | bank-chooser.default | 0.8513 |
| dark | order-outstanding.purchase | 0.8515 |
| dark | security.recover | 0.8519 |
| dark | lan.off | 0.8522 |
| light | order-outstanding.sales | 0.8524 |
| hc | lan.join-unreachable | 0.8530 |
| light | lan.off | 0.8540 |
| light | lan.on-empty | 0.8543 |
| dark | setup.welcome | 0.8543 |
| dark | order-outstanding.sales | 0.8545 |
| light | hi.setup.welcome | 0.8559 |
| light | import.wizard-pull-cancelled | 0.8560 |
| dark | import.wizard-map-refused | 0.8569 |
| dark | lan.on-empty | 0.8571 |
| hc | lan.join-wrong-code | 0.8577 |
| hc | setup.backup | 0.8584 |
| dark | start.recent | 0.8596 |
| dark | hi.setup.welcome | 0.8600 |
| light | import.wizard-map-refused | 0.8603 |
| light | start.recent | 0.8608 |
| hc | setup.rail | 0.8610 |
| light | voucher-type-pick.sales | 0.8619 |
| light | gst.gstr3b-not-loaded | 0.8623 |
| light | gst.gstr1-not-loaded | 0.8627 |
| dark | gst.gstr3b-not-loaded | 0.8637 |
| dark | gst.gstr1-not-loaded | 0.8639 |
| dark | payroll.not-maintained | 0.8641 |
| light | lan.joined | 0.8645 |
| light | payroll.not-maintained | 0.8658 |
| dark | review.empty | 0.8660 |
| light | review.empty | 0.8660 |
| dark | voucher-type-pick.sales | 0.8660 |
| dark | ai-settings.off | 0.8663 |
| dark | lan.joined | 0.8665 |
| hc | security.sign-in-wrong | 0.8675 |
| light | ai-settings.off | 0.8675 |
| light | bills-pending.purchase | 0.8682 |
| light | setup.backup | 0.8685 |
| light | bills-pending.sales | 0.8693 |
| dark | bills-pending.purchase | 0.8697 |
| hc | budget-list.default | 0.8703 |
| dark | bills-pending.sales | 0.8709 |
| hc | start.switch-empty | 0.8714 |
| dark | setup.backup | 0.8727 |
| hc | setup.done | 0.8729 |
| hc | lan.join-sign-in-wrong | 0.8731 |
| hc | budget-list.empty | 0.8733 |
| light | lan.join-unreachable | 0.8740 |
| light | security.unlock-wrong | 0.8751 |
| hc | security.unlock | 0.8758 |
| light | setup.rail | 0.8768 |
| dark | lan.join-unreachable | 0.8776 |
| hc | lan.join-connecting | 0.8780 |
| hc | security.sign-in | 0.8782 |
| light | lan.join-wrong-code | 0.8796 |
| dark | security.unlock-wrong | 0.8797 |
| dark | start.switch-empty | 0.8812 |
| dark | setup.rail | 0.8813 |
| light | start.switch-empty | 0.8823 |
| dark | lan.join-wrong-code | 0.8833 |
| light | budget-list.default | 0.8869 |
| dark | budget-list.default | 0.8884 |
| light | security.sign-in-wrong | 0.8918 |
| light | lan.join-sign-in-wrong | 0.8926 |
| light | lan.join-connecting | 0.8929 |
| hc | lan.join-sign-in | 0.8945 |
| hc | lan.join | 0.8946 |
| light | security.unlock | 0.8947 |
| dark | lan.join-sign-in-wrong | 0.8952 |
| dark | security.sign-in-wrong | 0.8952 |
| dark | lan.join-connecting | 0.8954 |
| light | security.sign-in | 0.8961 |
| dark | security.unlock | 0.8963 |
| dark | security.sign-in | 0.8964 |
| light | setup.done | 0.8977 |
| dark | budget-list.empty | 0.8981 |
| dark | setup.done | 0.9007 |
| light | budget-list.empty | 0.9020 |
| light | lan.join | 0.9079 |
| light | lan.join-sign-in | 0.9085 |
| dark | lan.join | 0.9097 |
| dark | lan.join-sign-in | 0.9103 |

## hc / small.home.default

SSIM 0.3915

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/small.home.default.webp" width="480" alt="mock hc small.home.default"></td>
<td><img src="app-captures/hc/small.home.default.webp" width="480" alt="app hc small.home.default"></td>
</tr>
</table>

## hc / small.balance-sheet.default

SSIM 0.4105

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/small.balance-sheet.default.webp" width="480" alt="mock hc small.balance-sheet.default"></td>
<td><img src="app-captures/hc/small.balance-sheet.default.webp" width="480" alt="app hc small.balance-sheet.default"></td>
</tr>
</table>

## hc / small.sales-invoice.default

SSIM 0.4132

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/small.sales-invoice.default.webp" width="480" alt="mock hc small.sales-invoice.default"></td>
<td><img src="app-captures/hc/small.sales-invoice.default.webp" width="480" alt="app hc small.sales-invoice.default"></td>
</tr>
</table>

## hc / import.file-overwritten

SSIM 0.4178

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.file-overwritten.webp" width="480" alt="mock hc import.file-overwritten"></td>
<td><img src="app-captures/hc/import.file-overwritten.webp" width="480" alt="app hc import.file-overwritten"></td>
</tr>
</table>

## hc / balance-sheet.monthly

SSIM 0.4193

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.monthly.webp" width="480" alt="mock hc balance-sheet.monthly"></td>
<td><img src="app-captures/hc/balance-sheet.monthly.webp" width="480" alt="app hc balance-sheet.monthly"></td>
</tr>
</table>

## hc / import.file-backed-up

SSIM 0.4207

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.file-backed-up.webp" width="480" alt="mock hc import.file-backed-up"></td>
<td><img src="app-captures/hc/import.file-backed-up.webp" width="480" alt="app hc import.file-backed-up"></td>
</tr>
</table>

## hc / hi.import.file-overwritten

SSIM 0.4291

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.import.file-overwritten.webp" width="480" alt="mock hc hi.import.file-overwritten"></td>
<td><img src="app-captures/hc/hi.import.file-overwritten.webp" width="480" alt="app hc hi.import.file-overwritten"></td>
</tr>
</table>

## hc / import.file-imported

SSIM 0.4292

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.file-imported.webp" width="480" alt="mock hc import.file-imported"></td>
<td><img src="app-captures/hc/import.file-imported.webp" width="480" alt="app hc import.file-imported"></td>
</tr>
</table>

## hc / import.file-transactions

SSIM 0.4355

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.file-transactions.webp" width="480" alt="mock hc import.file-transactions"></td>
<td><img src="app-captures/hc/import.file-transactions.webp" width="480" alt="app hc import.file-transactions"></td>
</tr>
</table>

## hc / import.file-error

SSIM 0.4372

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.file-error.webp" width="480" alt="mock hc import.file-error"></td>
<td><img src="app-captures/hc/import.file-error.webp" width="480" alt="app hc import.file-error"></td>
</tr>
</table>

## hc / hi.import.file-imported

SSIM 0.4395

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.import.file-imported.webp" width="480" alt="mock hc hi.import.file-imported"></td>
<td><img src="app-captures/hc/hi.import.file-imported.webp" width="480" alt="app hc hi.import.file-imported"></td>
</tr>
</table>

## hc / import.file-missing-choice

SSIM 0.4410

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.file-missing-choice.webp" width="480" alt="mock hc import.file-missing-choice"></td>
<td><img src="app-captures/hc/import.file-missing-choice.webp" width="480" alt="app hc import.file-missing-choice"></td>
</tr>
</table>

## hc / hi.import.file-backed-up

SSIM 0.4534

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.import.file-backed-up.webp" width="480" alt="mock hc hi.import.file-backed-up"></td>
<td><img src="app-captures/hc/hi.import.file-backed-up.webp" width="480" alt="app hc hi.import.file-backed-up"></td>
</tr>
</table>

## hc / import.file-masters

SSIM 0.4565

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.file-masters.webp" width="480" alt="mock hc import.file-masters"></td>
<td><img src="app-captures/hc/import.file-masters.webp" width="480" alt="app hc import.file-masters"></td>
</tr>
</table>

## hc / hi.import.file-transactions

SSIM 0.4566

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.import.file-transactions.webp" width="480" alt="mock hc hi.import.file-transactions"></td>
<td><img src="app-captures/hc/hi.import.file-transactions.webp" width="480" alt="app hc hi.import.file-transactions"></td>
</tr>
</table>

## hc / trial-balance.monthly

SSIM 0.4606

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/trial-balance.monthly.webp" width="480" alt="mock hc trial-balance.monthly"></td>
<td><img src="app-captures/hc/trial-balance.monthly.webp" width="480" alt="app hc trial-balance.monthly"></td>
</tr>
</table>

## hc / tds.statement-refused

SSIM 0.4616

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.statement-refused.webp" width="480" alt="mock hc tds.statement-refused"></td>
<td><img src="app-captures/hc/tds.statement-refused.webp" width="480" alt="app hc tds.statement-refused"></td>
</tr>
</table>

## hc / profit-and-loss.print-config

SSIM 0.4672

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.print-config.webp" width="480" alt="mock hc profit-and-loss.print-config"></td>
<td><img src="app-captures/hc/profit-and-loss.print-config.webp" width="480" alt="app hc profit-and-loss.print-config"></td>
</tr>
</table>

## hc / hi.import.file-masters

SSIM 0.4716

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.import.file-masters.webp" width="480" alt="mock hc hi.import.file-masters"></td>
<td><img src="app-captures/hc/hi.import.file-masters.webp" width="480" alt="app hc hi.import.file-masters"></td>
</tr>
</table>

## hc / sales-invoice.save-confirm

SSIM 0.4756

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.save-confirm.webp" width="480" alt="mock hc sales-invoice.save-confirm"></td>
<td><img src="app-captures/hc/sales-invoice.save-confirm.webp" width="480" alt="app hc sales-invoice.save-confirm"></td>
</tr>
</table>

## hc / tds.statement-written

SSIM 0.4759

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.statement-written.webp" width="480" alt="mock hc tds.statement-written"></td>
<td><img src="app-captures/hc/tds.statement-written.webp" width="480" alt="app hc tds.statement-written"></td>
</tr>
</table>

## hc / hi.import.file-error

SSIM 0.4783

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.import.file-error.webp" width="480" alt="mock hc hi.import.file-error"></td>
<td><img src="app-captures/hc/hi.import.file-error.webp" width="480" alt="app hc hi.import.file-error"></td>
</tr>
</table>

## hc / profit-and-loss.provisional

SSIM 0.4789

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.provisional.webp" width="480" alt="mock hc profit-and-loss.provisional"></td>
<td><img src="app-captures/hc/profit-and-loss.provisional.webp" width="480" alt="app hc profit-and-loss.provisional"></td>
</tr>
</table>

## hc / audit.default

SSIM 0.4800

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/audit.default.webp" width="480" alt="mock hc audit.default"></td>
<td><img src="app-captures/hc/audit.default.webp" width="480" alt="app hc audit.default"></td>
</tr>
</table>

## dark / profit-and-loss.print-config

SSIM 0.4867

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.print-config.webp" width="480" alt="mock dark profit-and-loss.print-config"></td>
<td><img src="app-captures/dark/profit-and-loss.print-config.webp" width="480" alt="app dark profit-and-loss.print-config"></td>
</tr>
</table>

## hc / tds.statement

SSIM 0.4868

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.statement.webp" width="480" alt="mock hc tds.statement"></td>
<td><img src="app-captures/hc/tds.statement.webp" width="480" alt="app hc tds.statement"></td>
</tr>
</table>

## hc / hi.import.file-missing-choice

SSIM 0.4876

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.import.file-missing-choice.webp" width="480" alt="mock hc hi.import.file-missing-choice"></td>
<td><img src="app-captures/hc/hi.import.file-missing-choice.webp" width="480" alt="app hc hi.import.file-missing-choice"></td>
</tr>
</table>

## hc / bank.ai-suggestions

SSIM 0.4883

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank.ai-suggestions.webp" width="480" alt="mock hc bank.ai-suggestions"></td>
<td><img src="app-captures/hc/bank.ai-suggestions.webp" width="480" alt="app hc bank.ai-suggestions"></td>
</tr>
</table>

## hc / day-book.month

SSIM 0.4884

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/day-book.month.webp" width="480" alt="mock hc day-book.month"></td>
<td><img src="app-captures/hc/day-book.month.webp" width="480" alt="app hc day-book.month"></td>
</tr>
</table>

## hc / payroll.pay-head-list

SSIM 0.4900

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.pay-head-list.webp" width="480" alt="mock hc payroll.pay-head-list"></td>
<td><img src="app-captures/hc/payroll.pay-head-list.webp" width="480" alt="app hc payroll.pay-head-list"></td>
</tr>
</table>

## hc / balance-sheet.provisional

SSIM 0.4929

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.provisional.webp" width="480" alt="mock hc balance-sheet.provisional"></td>
<td><img src="app-captures/hc/balance-sheet.provisional.webp" width="480" alt="app hc balance-sheet.provisional"></td>
</tr>
</table>

## hc / trial-balance.daily

SSIM 0.4930

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/trial-balance.daily.webp" width="480" alt="mock hc trial-balance.daily"></td>
<td><img src="app-captures/hc/trial-balance.daily.webp" width="480" alt="app hc trial-balance.daily"></td>
</tr>
</table>

## light / balance-sheet.monthly

SSIM 0.4945

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.monthly.webp" width="480" alt="mock light balance-sheet.monthly"></td>
<td><img src="app-captures/light/balance-sheet.monthly.webp" width="480" alt="app light balance-sheet.monthly"></td>
</tr>
</table>

## hc / import.checked-clean

SSIM 0.4958

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.checked-clean.webp" width="480" alt="mock hc import.checked-clean"></td>
<td><img src="app-captures/hc/import.checked-clean.webp" width="480" alt="app hc import.checked-clean"></td>
</tr>
</table>

## hc / bank.default

SSIM 0.4982

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank.default.webp" width="480" alt="mock hc bank.default"></td>
<td><img src="app-captures/hc/bank.default.webp" width="480" alt="app hc bank.default"></td>
</tr>
</table>

## hc / bank.offline-ai

SSIM 0.4982

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank.offline-ai.webp" width="480" alt="mock hc bank.offline-ai"></td>
<td><img src="app-captures/hc/bank.offline-ai.webp" width="480" alt="app hc bank.offline-ai"></td>
</tr>
</table>

## hc / ratio-analysis.default

SSIM 0.4984

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ratio-analysis.default.webp" width="480" alt="mock hc ratio-analysis.default"></td>
<td><img src="app-captures/hc/ratio-analysis.default.webp" width="480" alt="app hc ratio-analysis.default"></td>
</tr>
</table>

## hc / import.checked

SSIM 0.5016

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.checked.webp" width="480" alt="mock hc import.checked"></td>
<td><img src="app-captures/hc/import.checked.webp" width="480" alt="app hc import.checked"></td>
</tr>
</table>

## hc / backup.restore-refused

SSIM 0.5025

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.restore-refused.webp" width="480" alt="mock hc backup.restore-refused"></td>
<td><img src="app-captures/hc/backup.restore-refused.webp" width="480" alt="app hc backup.restore-refused"></td>
</tr>
</table>

## hc / einvoice.exported-cancel

SSIM 0.5037

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/einvoice.exported-cancel.webp" width="480" alt="mock hc einvoice.exported-cancel"></td>
<td><img src="app-captures/hc/einvoice.exported-cancel.webp" width="480" alt="app hc einvoice.exported-cancel"></td>
</tr>
</table>

## hc / profit-and-loss.detailed

SSIM 0.5045

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.detailed.webp" width="480" alt="mock hc profit-and-loss.detailed"></td>
<td><img src="app-captures/hc/profit-and-loss.detailed.webp" width="480" alt="app hc profit-and-loss.detailed"></td>
</tr>
</table>

## hc / day-book.type-list

SSIM 0.5082

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/day-book.type-list.webp" width="480" alt="mock hc day-book.type-list"></td>
<td><img src="app-captures/hc/day-book.type-list.webp" width="480" alt="app hc day-book.type-list"></td>
</tr>
</table>

## hc / masters.loading

SSIM 0.5085

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.loading.webp" width="480" alt="mock hc masters.loading"></td>
<td><img src="app-captures/hc/masters.loading.webp" width="480" alt="app hc masters.loading"></td>
</tr>
</table>

## hc / einvoice.exported

SSIM 0.5086

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/einvoice.exported.webp" width="480" alt="mock hc einvoice.exported"></td>
<td><img src="app-captures/hc/einvoice.exported.webp" width="480" alt="app hc einvoice.exported"></td>
</tr>
</table>

## hc / ai.ai-settings.local-downloading

SSIM 0.5113

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.ai-settings.local-downloading.webp" width="480" alt="mock hc ai.ai-settings.local-downloading"></td>
<td><img src="app-captures/hc/ai.ai-settings.local-downloading.webp" width="480" alt="app hc ai.ai-settings.local-downloading"></td>
</tr>
</table>

## hc / ai.ai-settings.local-ready

SSIM 0.5123

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.ai-settings.local-ready.webp" width="480" alt="mock hc ai.ai-settings.local-ready"></td>
<td><img src="app-captures/hc/ai.ai-settings.local-ready.webp" width="480" alt="app hc ai.ai-settings.local-ready"></td>
</tr>
</table>

## hc / sales-invoice.price-level

SSIM 0.5130

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.price-level.webp" width="480" alt="mock hc sales-invoice.price-level"></td>
<td><img src="app-captures/hc/sales-invoice.price-level.webp" width="480" alt="app hc sales-invoice.price-level"></td>
</tr>
</table>

## hc / sales-invoice.gstin-choose

SSIM 0.5143

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.gstin-choose.webp" width="480" alt="mock hc sales-invoice.gstin-choose"></td>
<td><img src="app-captures/hc/sales-invoice.gstin-choose.webp" width="480" alt="app hc sales-invoice.gstin-choose"></td>
</tr>
</table>

## hc / import.failed

SSIM 0.5146

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.failed.webp" width="480" alt="mock hc import.failed"></td>
<td><img src="app-captures/hc/import.failed.webp" width="480" alt="app hc import.failed"></td>
</tr>
</table>

## hc / backup.updates-file-differs

SSIM 0.5156

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.updates-file-differs.webp" width="480" alt="mock hc backup.updates-file-differs"></td>
<td><img src="app-captures/hc/backup.updates-file-differs.webp" width="480" alt="app hc backup.updates-file-differs"></td>
</tr>
</table>

## light / small.sales-invoice.default

SSIM 0.5159

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/small.sales-invoice.default.webp" width="480" alt="mock light small.sales-invoice.default"></td>
<td><img src="app-captures/light/small.sales-invoice.default.webp" width="480" alt="app light small.sales-invoice.default"></td>
</tr>
</table>

## hc / backup.updates-file-matches

SSIM 0.5159

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.updates-file-matches.webp" width="480" alt="mock hc backup.updates-file-matches"></td>
<td><img src="app-captures/hc/backup.updates-file-matches.webp" width="480" alt="app hc backup.updates-file-matches"></td>
</tr>
</table>

## hc / bank.in-books

SSIM 0.5164

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank.in-books.webp" width="480" alt="mock hc bank.in-books"></td>
<td><img src="app-captures/hc/bank.in-books.webp" width="480" alt="app hc bank.in-books"></td>
</tr>
</table>

## hc / import.no-company

SSIM 0.5167

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.no-company.webp" width="480" alt="mock hc import.no-company"></td>
<td><img src="app-captures/hc/import.no-company.webp" width="480" alt="app hc import.no-company"></td>
</tr>
</table>

## hc / hi.bank.default

SSIM 0.5169

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.bank.default.webp" width="480" alt="mock hc hi.bank.default"></td>
<td><img src="app-captures/hc/hi.bank.default.webp" width="480" alt="app hc hi.bank.default"></td>
</tr>
</table>

## dark / balance-sheet.monthly

SSIM 0.5170

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.monthly.webp" width="480" alt="mock dark balance-sheet.monthly"></td>
<td><img src="app-captures/dark/balance-sheet.monthly.webp" width="480" alt="app dark balance-sheet.monthly"></td>
</tr>
</table>

## hc / payment.alter-double-entry

SSIM 0.5209

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payment.alter-double-entry.webp" width="480" alt="mock hc payment.alter-double-entry"></td>
<td><img src="app-captures/hc/payment.alter-double-entry.webp" width="480" alt="app hc payment.alter-double-entry"></td>
</tr>
</table>

## hc / einvoice.export

SSIM 0.5215

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/einvoice.export.webp" width="480" alt="mock hc einvoice.export"></td>
<td><img src="app-captures/hc/einvoice.export.webp" width="480" alt="app hc einvoice.export"></td>
</tr>
</table>

## hc / import.refused

SSIM 0.5228

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.refused.webp" width="480" alt="mock hc import.refused"></td>
<td><img src="app-captures/hc/import.refused.webp" width="480" alt="app hc import.refused"></td>
</tr>
</table>

## hc / sales-invoice.gstin-chosen

SSIM 0.5229

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.gstin-chosen.webp" width="480" alt="mock hc sales-invoice.gstin-chosen"></td>
<td><img src="app-captures/hc/sales-invoice.gstin-chosen.webp" width="480" alt="app hc sales-invoice.gstin-chosen"></td>
</tr>
</table>

## hc / gst.unpaid-bills-no-filing

SSIM 0.5230

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.unpaid-bills-no-filing.webp" width="480" alt="mock hc gst.unpaid-bills-no-filing"></td>
<td><img src="app-captures/hc/gst.unpaid-bills-no-filing.webp" width="480" alt="app hc gst.unpaid-bills-no-filing"></td>
</tr>
</table>

## hc / sales-invoice.forex-bills

SSIM 0.5231

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.forex-bills.webp" width="480" alt="mock hc sales-invoice.forex-bills"></td>
<td><img src="app-captures/hc/sales-invoice.forex-bills.webp" width="480" alt="app hc sales-invoice.forex-bills"></td>
</tr>
</table>

## hc / bank.rule-voucher

SSIM 0.5236

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank.rule-voucher.webp" width="480" alt="mock hc bank.rule-voucher"></td>
<td><img src="app-captures/hc/bank.rule-voucher.webp" width="480" alt="app hc bank.rule-voucher"></td>
</tr>
</table>

## hc / trial-balance.default

SSIM 0.5255

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/trial-balance.default.webp" width="480" alt="mock hc trial-balance.default"></td>
<td><img src="app-captures/hc/trial-balance.default.webp" width="480" alt="app hc trial-balance.default"></td>
</tr>
</table>

## dark / small.home.default

SSIM 0.5281

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/small.home.default.webp" width="480" alt="mock dark small.home.default"></td>
<td><img src="app-captures/dark/small.home.default.webp" width="480" alt="app dark small.home.default"></td>
</tr>
</table>

## hc / tds.statement-abroad

SSIM 0.5293

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.statement-abroad.webp" width="480" alt="mock hc tds.statement-abroad"></td>
<td><img src="app-captures/hc/tds.statement-abroad.webp" width="480" alt="app hc tds.statement-abroad"></td>
</tr>
</table>

## hc / backup.restored

SSIM 0.5297

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.restored.webp" width="480" alt="mock hc backup.restored"></td>
<td><img src="app-captures/hc/backup.restored.webp" width="480" alt="app hc backup.restored"></td>
</tr>
</table>

## dark / small.sales-invoice.default

SSIM 0.5297

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/small.sales-invoice.default.webp" width="480" alt="mock dark small.sales-invoice.default"></td>
<td><img src="app-captures/dark/small.sales-invoice.default.webp" width="480" alt="app dark small.sales-invoice.default"></td>
</tr>
</table>

## hc / bank.create-voucher

SSIM 0.5299

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank.create-voucher.webp" width="480" alt="mock hc bank.create-voucher"></td>
<td><img src="app-captures/hc/bank.create-voucher.webp" width="480" alt="app hc bank.create-voucher"></td>
</tr>
</table>

## hc / bank.rules

SSIM 0.5303

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank.rules.webp" width="480" alt="mock hc bank.rules"></td>
<td><img src="app-captures/hc/bank.rules.webp" width="480" alt="app hc bank.rules"></td>
</tr>
</table>

## hc / home.nudge-open

SSIM 0.5305

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.nudge-open.webp" width="480" alt="mock hc home.nudge-open"></td>
<td><img src="app-captures/hc/home.nudge-open.webp" width="480" alt="app hc home.nudge-open"></td>
</tr>
</table>

## hc / balance-sheet.detailed

SSIM 0.5321

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.detailed.webp" width="480" alt="mock hc balance-sheet.detailed"></td>
<td><img src="app-captures/hc/balance-sheet.detailed.webp" width="480" alt="app hc balance-sheet.detailed"></td>
</tr>
</table>

## hc / tds.statement-27q

SSIM 0.5325

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.statement-27q.webp" width="480" alt="mock hc tds.statement-27q"></td>
<td><img src="app-captures/hc/tds.statement-27q.webp" width="480" alt="app hc tds.statement-27q"></td>
</tr>
</table>

## hc / einvoice.export-cancel

SSIM 0.5336

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/einvoice.export-cancel.webp" width="480" alt="mock hc einvoice.export-cancel"></td>
<td><img src="app-captures/hc/einvoice.export-cancel.webp" width="480" alt="app hc einvoice.export-cancel"></td>
</tr>
</table>

## hc / backup.upgraded

SSIM 0.5345

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.upgraded.webp" width="480" alt="mock hc backup.upgraded"></td>
<td><img src="app-captures/hc/backup.upgraded.webp" width="480" alt="app hc backup.upgraded"></td>
</tr>
</table>

## dark / profit-and-loss.print-range-error

SSIM 0.5358

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.print-range-error.webp" width="480" alt="mock dark profit-and-loss.print-range-error"></td>
<td><img src="app-captures/dark/profit-and-loss.print-range-error.webp" width="480" alt="app dark profit-and-loss.print-range-error"></td>
</tr>
</table>

## hc / einvoice.bulk-imported

SSIM 0.5360

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/einvoice.bulk-imported.webp" width="480" alt="mock hc einvoice.bulk-imported"></td>
<td><img src="app-captures/hc/einvoice.bulk-imported.webp" width="480" alt="app hc einvoice.bulk-imported"></td>
</tr>
</table>

## hc / ai.review.default

SSIM 0.5360

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.review.default.webp" width="480" alt="mock hc ai.review.default"></td>
<td><img src="app-captures/hc/ai.review.default.webp" width="480" alt="app hc ai.review.default"></td>
</tr>
</table>

## hc / sales-invoice.godown-allocation

SSIM 0.5367

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.godown-allocation.webp" width="480" alt="mock hc sales-invoice.godown-allocation"></td>
<td><img src="app-captures/hc/sales-invoice.godown-allocation.webp" width="480" alt="app hc sales-invoice.godown-allocation"></td>
</tr>
</table>

## hc / gst.gstr3b

SSIM 0.5374

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.gstr3b.webp" width="480" alt="mock hc gst.gstr3b"></td>
<td><img src="app-captures/hc/gst.gstr3b.webp" width="480" alt="app hc gst.gstr3b"></td>
</tr>
</table>

## hc / import.pulled-again

SSIM 0.5378

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.pulled-again.webp" width="480" alt="mock hc import.pulled-again"></td>
<td><img src="app-captures/hc/import.pulled-again.webp" width="480" alt="app hc import.pulled-again"></td>
</tr>
</table>

## hc / trial-balance.auto-column

SSIM 0.5396

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/trial-balance.auto-column.webp" width="480" alt="mock hc trial-balance.auto-column"></td>
<td><img src="app-captures/hc/trial-balance.auto-column.webp" width="480" alt="app hc trial-balance.auto-column"></td>
</tr>
</table>

## hc / sales-invoice.batch-allocation

SSIM 0.5404

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.batch-allocation.webp" width="480" alt="mock hc sales-invoice.batch-allocation"></td>
<td><img src="app-captures/hc/sales-invoice.batch-allocation.webp" width="480" alt="app hc sales-invoice.batch-allocation"></td>
</tr>
</table>

## hc / profit-and-loss.print-range-error

SSIM 0.5416

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.print-range-error.webp" width="480" alt="mock hc profit-and-loss.print-range-error"></td>
<td><img src="app-captures/hc/profit-and-loss.print-range-error.webp" width="480" alt="app hc profit-and-loss.print-range-error"></td>
</tr>
</table>

## hc / sales-invoice.as-voucher

SSIM 0.5416

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.as-voucher.webp" width="480" alt="mock hc sales-invoice.as-voucher"></td>
<td><img src="app-captures/hc/sales-invoice.as-voucher.webp" width="480" alt="app hc sales-invoice.as-voucher"></td>
</tr>
</table>

## dark / profit-and-loss.print-preview

SSIM 0.5431

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.print-preview.webp" width="480" alt="mock dark profit-and-loss.print-preview"></td>
<td><img src="app-captures/dark/profit-and-loss.print-preview.webp" width="480" alt="app dark profit-and-loss.print-preview"></td>
</tr>
</table>

## hc / ai.purchase-bill.needs-review

SSIM 0.5431

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.purchase-bill.needs-review.webp" width="480" alt="mock hc ai.purchase-bill.needs-review"></td>
<td><img src="app-captures/hc/ai.purchase-bill.needs-review.webp" width="480" alt="app hc ai.purchase-bill.needs-review"></td>
</tr>
</table>

## hc / sales-invoice.tracking

SSIM 0.5449

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.tracking.webp" width="480" alt="mock hc sales-invoice.tracking"></td>
<td><img src="app-captures/hc/sales-invoice.tracking.webp" width="480" alt="app hc sales-invoice.tracking"></td>
</tr>
</table>

## light / small.balance-sheet.default

SSIM 0.5464

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/small.balance-sheet.default.webp" width="480" alt="mock light small.balance-sheet.default"></td>
<td><img src="app-captures/light/small.balance-sheet.default.webp" width="480" alt="app light small.balance-sheet.default"></td>
</tr>
</table>

## hc / ai.ai-settings.local-download-failed

SSIM 0.5466

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.ai-settings.local-download-failed.webp" width="480" alt="mock hc ai.ai-settings.local-download-failed"></td>
<td><img src="app-captures/hc/ai.ai-settings.local-download-failed.webp" width="480" alt="app hc ai.ai-settings.local-download-failed"></td>
</tr>
</table>

## dark / receipt.alter-reconciled

SSIM 0.5470

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/receipt.alter-reconciled.webp" width="480" alt="mock dark receipt.alter-reconciled"></td>
<td><img src="app-captures/dark/receipt.alter-reconciled.webp" width="480" alt="app dark receipt.alter-reconciled"></td>
</tr>
</table>

## light / small.home.default

SSIM 0.5477

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/small.home.default.webp" width="480" alt="mock light small.home.default"></td>
<td><img src="app-captures/light/small.home.default.webp" width="480" alt="app light small.home.default"></td>
</tr>
</table>

## hc / sales-invoice.against-order

SSIM 0.5487

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.against-order.webp" width="480" alt="mock hc sales-invoice.against-order"></td>
<td><img src="app-captures/hc/sales-invoice.against-order.webp" width="480" alt="app hc sales-invoice.against-order"></td>
</tr>
</table>

## hc / budget-columns.as-at-group

SSIM 0.5488

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budget-columns.as-at-group.webp" width="480" alt="mock hc budget-columns.as-at-group"></td>
<td><img src="app-captures/hc/budget-columns.as-at-group.webp" width="480" alt="app hc budget-columns.as-at-group"></td>
</tr>
</table>

## hc / payroll.salary-refused

SSIM 0.5491

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.salary-refused.webp" width="480" alt="mock hc payroll.salary-refused"></td>
<td><img src="app-captures/hc/payroll.salary-refused.webp" width="480" alt="app hc payroll.salary-refused"></td>
</tr>
</table>

## hc / import.imported

SSIM 0.5499

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.imported.webp" width="480" alt="mock hc import.imported"></td>
<td><img src="app-captures/hc/import.imported.webp" width="480" alt="app hc import.imported"></td>
</tr>
</table>

## hc / profit-and-loss.print-preview

SSIM 0.5506

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.print-preview.webp" width="480" alt="mock hc profit-and-loss.print-preview"></td>
<td><img src="app-captures/hc/profit-and-loss.print-preview.webp" width="480" alt="app hc profit-and-loss.print-preview"></td>
</tr>
</table>

## hc / party-docs.done

SSIM 0.5519

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/party-docs.done.webp" width="480" alt="mock hc party-docs.done"></td>
<td><img src="app-captures/hc/party-docs.done.webp" width="480" alt="app hc party-docs.done"></td>
</tr>
</table>

## hc / profit-and-loss.auto-column

SSIM 0.5529

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.auto-column.webp" width="480" alt="mock hc profit-and-loss.auto-column"></td>
<td><img src="app-captures/hc/profit-and-loss.auto-column.webp" width="480" alt="app hc profit-and-loss.auto-column"></td>
</tr>
</table>

## hc / balance-sheet.voucher-irn-recorded

SSIM 0.5532

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-irn-recorded.webp" width="480" alt="mock hc balance-sheet.voucher-irn-recorded"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-irn-recorded.webp" width="480" alt="app hc balance-sheet.voucher-irn-recorded"></td>
</tr>
</table>

## hc / balance-sheet.loading

SSIM 0.5535

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.loading.webp" width="480" alt="mock hc balance-sheet.loading"></td>
<td><img src="app-captures/hc/balance-sheet.loading.webp" width="480" alt="app hc balance-sheet.loading"></td>
</tr>
</table>

## hc / balance-sheet.voucher-irn-refused

SSIM 0.5555

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-irn-refused.webp" width="480" alt="mock hc balance-sheet.voucher-irn-refused"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-irn-refused.webp" width="480" alt="app hc balance-sheet.voucher-irn-refused"></td>
</tr>
</table>

## dark / import.file-transactions

SSIM 0.5556

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.file-transactions.webp" width="480" alt="mock dark import.file-transactions"></td>
<td><img src="app-captures/dark/import.file-transactions.webp" width="480" alt="app dark import.file-transactions"></td>
</tr>
</table>

## hc / balance-sheet.voucher-irn-mismatch

SSIM 0.5558

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-irn-mismatch.webp" width="480" alt="mock hc balance-sheet.voucher-irn-mismatch"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-irn-mismatch.webp" width="480" alt="app hc balance-sheet.voucher-irn-mismatch"></td>
</tr>
</table>

## hc / balance-sheet.auto-column

SSIM 0.5560

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.auto-column.webp" width="480" alt="mock hc balance-sheet.auto-column"></td>
<td><img src="app-captures/hc/balance-sheet.auto-column.webp" width="480" alt="app hc balance-sheet.auto-column"></td>
</tr>
</table>

## hc / gst.unpaid-bills-due

SSIM 0.5570

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.unpaid-bills-due.webp" width="480" alt="mock hc gst.unpaid-bills-due"></td>
<td><img src="app-captures/hc/gst.unpaid-bills-due.webp" width="480" alt="app hc gst.unpaid-bills-due"></td>
</tr>
</table>

## hc / sales-invoice.einvoice-not-ready

SSIM 0.5573

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.einvoice-not-ready.webp" width="480" alt="mock hc sales-invoice.einvoice-not-ready"></td>
<td><img src="app-captures/hc/sales-invoice.einvoice-not-ready.webp" width="480" alt="app hc sales-invoice.einvoice-not-ready"></td>
</tr>
</table>

## hc / payroll.form138-refused

SSIM 0.5574

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.form138-refused.webp" width="480" alt="mock hc payroll.form138-refused"></td>
<td><img src="app-captures/hc/payroll.form138-refused.webp" width="480" alt="app hc payroll.form138-refused"></td>
</tr>
</table>

## hc / sales-invoice.alter-forex

SSIM 0.5578

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.alter-forex.webp" width="480" alt="mock hc sales-invoice.alter-forex"></td>
<td><img src="app-captures/hc/sales-invoice.alter-forex.webp" width="480" alt="app hc sales-invoice.alter-forex"></td>
</tr>
</table>

## hc / gst.unpaid-bills

SSIM 0.5580

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.unpaid-bills.webp" width="480" alt="mock hc gst.unpaid-bills"></td>
<td><img src="app-captures/hc/gst.unpaid-bills.webp" width="480" alt="app hc gst.unpaid-bills"></td>
</tr>
</table>

## dark / import.file-masters

SSIM 0.5582

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.file-masters.webp" width="480" alt="mock dark import.file-masters"></td>
<td><img src="app-captures/dark/import.file-masters.webp" width="480" alt="app dark import.file-masters"></td>
</tr>
</table>

## hc / budget-columns.as-at

SSIM 0.5584

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budget-columns.as-at.webp" width="480" alt="mock hc budget-columns.as-at"></td>
<td><img src="app-captures/hc/budget-columns.as-at.webp" width="480" alt="app hc budget-columns.as-at"></td>
</tr>
</table>

## hc / budget-columns.trial-balance

SSIM 0.5586

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budget-columns.trial-balance.webp" width="480" alt="mock hc budget-columns.trial-balance"></td>
<td><img src="app-captures/hc/budget-columns.trial-balance.webp" width="480" alt="app hc budget-columns.trial-balance"></td>
</tr>
</table>

## hc / sales-invoice.manual-override

SSIM 0.5589

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.manual-override.webp" width="480" alt="mock hc sales-invoice.manual-override"></td>
<td><img src="app-captures/hc/sales-invoice.manual-override.webp" width="480" alt="app hc sales-invoice.manual-override"></td>
</tr>
</table>

## hc / gst-registrations.added

SSIM 0.5594

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst-registrations.added.webp" width="480" alt="mock hc gst-registrations.added"></td>
<td><img src="app-captures/hc/gst-registrations.added.webp" width="480" alt="app hc gst-registrations.added"></td>
</tr>
</table>

## hc / gst-registrations.counted

SSIM 0.5610

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst-registrations.counted.webp" width="480" alt="mock hc gst-registrations.counted"></td>
<td><img src="app-captures/hc/gst-registrations.counted.webp" width="480" alt="app hc gst-registrations.counted"></td>
</tr>
</table>

## light / trial-balance.daily

SSIM 0.5619

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/trial-balance.daily.webp" width="480" alt="mock light trial-balance.daily"></td>
<td><img src="app-captures/light/trial-balance.daily.webp" width="480" alt="app light trial-balance.daily"></td>
</tr>
</table>

## hc / backup.backed-up

SSIM 0.5625

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.backed-up.webp" width="480" alt="mock hc backup.backed-up"></td>
<td><img src="app-captures/hc/backup.backed-up.webp" width="480" alt="app hc backup.backed-up"></td>
</tr>
</table>

## light / import.file-transactions

SSIM 0.5633

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.file-transactions.webp" width="480" alt="mock light import.file-transactions"></td>
<td><img src="app-captures/light/import.file-transactions.webp" width="480" alt="app light import.file-transactions"></td>
</tr>
</table>

## hc / sales-invoice.cost-centres

SSIM 0.5634

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.cost-centres.webp" width="480" alt="mock hc sales-invoice.cost-centres"></td>
<td><img src="app-captures/hc/sales-invoice.cost-centres.webp" width="480" alt="app hc sales-invoice.cost-centres"></td>
</tr>
</table>

## hc / stock-summary.provisional

SSIM 0.5642

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-summary.provisional.webp" width="480" alt="mock hc stock-summary.provisional"></td>
<td><img src="app-captures/hc/stock-summary.provisional.webp" width="480" alt="app hc stock-summary.provisional"></td>
</tr>
</table>

## light / import.file-masters

SSIM 0.5654

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.file-masters.webp" width="480" alt="mock light import.file-masters"></td>
<td><img src="app-captures/light/import.file-masters.webp" width="480" alt="app light import.file-masters"></td>
</tr>
</table>

## hc / balance-sheet.voucher-irn-type

SSIM 0.5656

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-irn-type.webp" width="480" alt="mock hc balance-sheet.voucher-irn-type"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-irn-type.webp" width="480" alt="app hc balance-sheet.voucher-irn-type"></td>
</tr>
</table>

## hc / backup.updates-available

SSIM 0.5656

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.updates-available.webp" width="480" alt="mock hc backup.updates-available"></td>
<td><img src="app-captures/hc/backup.updates-available.webp" width="480" alt="app hc backup.updates-available"></td>
</tr>
</table>

## hc / ai.purchase-bill.reading

SSIM 0.5660

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.purchase-bill.reading.webp" width="480" alt="mock hc ai.purchase-bill.reading"></td>
<td><img src="app-captures/hc/ai.purchase-bill.reading.webp" width="480" alt="app hc ai.purchase-bill.reading"></td>
</tr>
</table>

## hc / ai.quick-entry.proposal

SSIM 0.5661

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.quick-entry.proposal.webp" width="480" alt="mock hc ai.quick-entry.proposal"></td>
<td><img src="app-captures/hc/ai.quick-entry.proposal.webp" width="480" alt="app hc ai.quick-entry.proposal"></td>
</tr>
</table>

## hc / balance-sheet.ledger-daily

SSIM 0.5664

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.ledger-daily.webp" width="480" alt="mock hc balance-sheet.ledger-daily"></td>
<td><img src="app-captures/hc/balance-sheet.ledger-daily.webp" width="480" alt="app hc balance-sheet.ledger-daily"></td>
</tr>
</table>

## hc / balance-sheet.ledger-daily-highlow

SSIM 0.5664

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.ledger-daily-highlow.webp" width="480" alt="mock hc balance-sheet.ledger-daily-highlow"></td>
<td><img src="app-captures/hc/balance-sheet.ledger-daily-highlow.webp" width="480" alt="app hc balance-sheet.ledger-daily-highlow"></td>
</tr>
</table>

## hc / backup.restore

SSIM 0.5673

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.restore.webp" width="480" alt="mock hc backup.restore"></td>
<td><img src="app-captures/hc/backup.restore.webp" width="480" alt="app hc backup.restore"></td>
</tr>
</table>

## dark / small.balance-sheet.default

SSIM 0.5673

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/small.balance-sheet.default.webp" width="480" alt="mock dark small.balance-sheet.default"></td>
<td><img src="app-captures/dark/small.balance-sheet.default.webp" width="480" alt="app dark small.balance-sheet.default"></td>
</tr>
</table>

## hc / balance-sheet.ledger-daily-configure

SSIM 0.5674

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.ledger-daily-configure.webp" width="480" alt="mock hc balance-sheet.ledger-daily-configure"></td>
<td><img src="app-captures/hc/balance-sheet.ledger-daily-configure.webp" width="480" alt="app hc balance-sheet.ledger-daily-configure"></td>
</tr>
</table>

## hc / receipt.alter-reconciled

SSIM 0.5688

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/receipt.alter-reconciled.webp" width="480" alt="mock hc receipt.alter-reconciled"></td>
<td><img src="app-captures/hc/receipt.alter-reconciled.webp" width="480" alt="app hc receipt.alter-reconciled"></td>
</tr>
</table>

## hc / payment.alter-cost-categories

SSIM 0.5698

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payment.alter-cost-categories.webp" width="480" alt="mock hc payment.alter-cost-categories"></td>
<td><img src="app-captures/hc/payment.alter-cost-categories.webp" width="480" alt="app hc payment.alter-cost-categories"></td>
</tr>
</table>

## hc / home.host-lost

SSIM 0.5701

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.host-lost.webp" width="480" alt="mock hc home.host-lost"></td>
<td><img src="app-captures/hc/home.host-lost.webp" width="480" alt="app hc home.host-lost"></td>
</tr>
</table>

## hc / profit-and-loss.print-failed

SSIM 0.5704

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.print-failed.webp" width="480" alt="mock hc profit-and-loss.print-failed"></td>
<td><img src="app-captures/hc/profit-and-loss.print-failed.webp" width="480" alt="app hc profit-and-loss.print-failed"></td>
</tr>
</table>

## hc / balance-sheet.voucher-einvoice-exported

SSIM 0.5705

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-einvoice-exported.webp" width="480" alt="mock hc balance-sheet.voucher-einvoice-exported"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-einvoice-exported.webp" width="480" alt="app hc balance-sheet.voucher-einvoice-exported"></td>
</tr>
</table>

## dark / hi.import.file-transactions

SSIM 0.5705

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.import.file-transactions.webp" width="480" alt="mock dark hi.import.file-transactions"></td>
<td><img src="app-captures/dark/hi.import.file-transactions.webp" width="480" alt="app dark hi.import.file-transactions"></td>
</tr>
</table>

## hc / sales-invoice.as-voucher-cost-centres

SSIM 0.5707

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.as-voucher-cost-centres.webp" width="480" alt="mock hc sales-invoice.as-voucher-cost-centres"></td>
<td><img src="app-captures/hc/sales-invoice.as-voucher-cost-centres.webp" width="480" alt="app hc sales-invoice.as-voucher-cost-centres"></td>
</tr>
</table>

## hc / home.new-tab

SSIM 0.5711

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.new-tab.webp" width="480" alt="mock hc home.new-tab"></td>
<td><img src="app-captures/hc/home.new-tab.webp" width="480" alt="app hc home.new-tab"></td>
</tr>
</table>

## hc / import.check-failed

SSIM 0.5720

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.check-failed.webp" width="480" alt="mock hc import.check-failed"></td>
<td><img src="app-captures/hc/import.check-failed.webp" width="480" alt="app hc import.check-failed"></td>
</tr>
</table>

## hc / masters.ledgers

SSIM 0.5721

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.ledgers.webp" width="480" alt="mock hc masters.ledgers"></td>
<td><img src="app-captures/hc/masters.ledgers.webp" width="480" alt="app hc masters.ledgers"></td>
</tr>
</table>

## hc / ai.ai-settings.cloud

SSIM 0.5721

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.ai-settings.cloud.webp" width="480" alt="mock hc ai.ai-settings.cloud"></td>
<td><img src="app-captures/hc/ai.ai-settings.cloud.webp" width="480" alt="app hc ai.ai-settings.cloud"></td>
</tr>
</table>

## hc / profit-and-loss.print-busy

SSIM 0.5725

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.print-busy.webp" width="480" alt="mock hc profit-and-loss.print-busy"></td>
<td><img src="app-captures/hc/profit-and-loss.print-busy.webp" width="480" alt="app hc profit-and-loss.print-busy"></td>
</tr>
</table>

## hc / ai.quick-entry.rejected

SSIM 0.5726

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.quick-entry.rejected.webp" width="480" alt="mock hc ai.quick-entry.rejected"></td>
<td><img src="app-captures/hc/ai.quick-entry.rejected.webp" width="480" alt="app hc ai.quick-entry.rejected"></td>
</tr>
</table>

## hc / import.default

SSIM 0.5729

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.default.webp" width="480" alt="mock hc import.default"></td>
<td><img src="app-captures/hc/import.default.webp" width="480" alt="app hc import.default"></td>
</tr>
</table>

## dark / import.file-backed-up

SSIM 0.5739

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.file-backed-up.webp" width="480" alt="mock dark import.file-backed-up"></td>
<td><img src="app-captures/dark/import.file-backed-up.webp" width="480" alt="app dark import.file-backed-up"></td>
</tr>
</table>

## dark / tds.statement-refused

SSIM 0.5741

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.statement-refused.webp" width="480" alt="mock dark tds.statement-refused"></td>
<td><img src="app-captures/dark/tds.statement-refused.webp" width="480" alt="app dark tds.statement-refused"></td>
</tr>
</table>

## dark / tds.statement-written

SSIM 0.5742

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.statement-written.webp" width="480" alt="mock dark tds.statement-written"></td>
<td><img src="app-captures/dark/tds.statement-written.webp" width="480" alt="app dark tds.statement-written"></td>
</tr>
</table>

## light / import.file-error

SSIM 0.5743

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.file-error.webp" width="480" alt="mock light import.file-error"></td>
<td><img src="app-captures/light/import.file-error.webp" width="480" alt="app light import.file-error"></td>
</tr>
</table>

## light / payroll.pay-head-list

SSIM 0.5743

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.pay-head-list.webp" width="480" alt="mock light payroll.pay-head-list"></td>
<td><img src="app-captures/light/payroll.pay-head-list.webp" width="480" alt="app light payroll.pay-head-list"></td>
</tr>
</table>

## hc / import.port-error

SSIM 0.5743

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.port-error.webp" width="480" alt="mock hc import.port-error"></td>
<td><img src="app-captures/hc/import.port-error.webp" width="480" alt="app hc import.port-error"></td>
</tr>
</table>

## hc / balance-sheet.default

SSIM 0.5753

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.default.webp" width="480" alt="mock hc balance-sheet.default"></td>
<td><img src="app-captures/hc/balance-sheet.default.webp" width="480" alt="app hc balance-sheet.default"></td>
</tr>
</table>

## hc / ai.purchase-bill.ledger-lines

SSIM 0.5756

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.purchase-bill.ledger-lines.webp" width="480" alt="mock hc ai.purchase-bill.ledger-lines"></td>
<td><img src="app-captures/hc/ai.purchase-bill.ledger-lines.webp" width="480" alt="app hc ai.purchase-bill.ledger-lines"></td>
</tr>
</table>

## dark / import.file-overwritten

SSIM 0.5758

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.file-overwritten.webp" width="480" alt="mock dark import.file-overwritten"></td>
<td><img src="app-captures/dark/import.file-overwritten.webp" width="480" alt="app dark import.file-overwritten"></td>
</tr>
</table>

## hc / import.validation-error

SSIM 0.5759

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.validation-error.webp" width="480" alt="mock hc import.validation-error"></td>
<td><img src="app-captures/hc/import.validation-error.webp" width="480" alt="app hc import.validation-error"></td>
</tr>
</table>

## hc / home.gst-unsupported

SSIM 0.5759

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.gst-unsupported.webp" width="480" alt="mock hc home.gst-unsupported"></td>
<td><img src="app-captures/hc/home.gst-unsupported.webp" width="480" alt="app hc home.gst-unsupported"></td>
</tr>
</table>

## hc / profit-and-loss.print-saved

SSIM 0.5761

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.print-saved.webp" width="480" alt="mock hc profit-and-loss.print-saved"></td>
<td><img src="app-captures/hc/profit-and-loss.print-saved.webp" width="480" alt="app hc profit-and-loss.print-saved"></td>
</tr>
</table>

## hc / balance-sheet.voucher-irn-cancel

SSIM 0.5763

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-irn-cancel.webp" width="480" alt="mock hc balance-sheet.voucher-irn-cancel"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-irn-cancel.webp" width="480" alt="app hc balance-sheet.voucher-irn-cancel"></td>
</tr>
</table>

## hc / backup.restore-encrypted

SSIM 0.5769

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.restore-encrypted.webp" width="480" alt="mock hc backup.restore-encrypted"></td>
<td><img src="app-captures/hc/backup.restore-encrypted.webp" width="480" alt="app hc backup.restore-encrypted"></td>
</tr>
</table>

## hc / sales-invoice.alter-cash

SSIM 0.5770

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.alter-cash.webp" width="480" alt="mock hc sales-invoice.alter-cash"></td>
<td><img src="app-captures/hc/sales-invoice.alter-cash.webp" width="480" alt="app hc sales-invoice.alter-cash"></td>
</tr>
</table>

## hc / sales-invoice.tcs

SSIM 0.5774

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.tcs.webp" width="480" alt="mock hc sales-invoice.tcs"></td>
<td><img src="app-captures/hc/sales-invoice.tcs.webp" width="480" alt="app hc sales-invoice.tcs"></td>
</tr>
</table>

## hc / outstanding.receivables

SSIM 0.5775

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/outstanding.receivables.webp" width="480" alt="mock hc outstanding.receivables"></td>
<td><img src="app-captures/hc/outstanding.receivables.webp" width="480" alt="app hc outstanding.receivables"></td>
</tr>
</table>

## dark / import.checked-clean

SSIM 0.5775

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.checked-clean.webp" width="480" alt="mock dark import.checked-clean"></td>
<td><img src="app-captures/dark/import.checked-clean.webp" width="480" alt="app dark import.checked-clean"></td>
</tr>
</table>

## dark / import.checked

SSIM 0.5778

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.checked.webp" width="480" alt="mock dark import.checked"></td>
<td><img src="app-captures/dark/import.checked.webp" width="480" alt="app dark import.checked"></td>
</tr>
</table>

## hc / payroll.form138

SSIM 0.5779

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.form138.webp" width="480" alt="mock hc payroll.form138"></td>
<td><img src="app-captures/hc/payroll.form138.webp" width="480" alt="app hc payroll.form138"></td>
</tr>
</table>

## hc / ai.ai-settings.local

SSIM 0.5781

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.ai-settings.local.webp" width="480" alt="mock hc ai.ai-settings.local"></td>
<td><img src="app-captures/hc/ai.ai-settings.local.webp" width="480" alt="app hc ai.ai-settings.local"></td>
</tr>
</table>

## light / trial-balance.monthly

SSIM 0.5782

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/trial-balance.monthly.webp" width="480" alt="mock light trial-balance.monthly"></td>
<td><img src="app-captures/light/trial-balance.monthly.webp" width="480" alt="app light trial-balance.monthly"></td>
</tr>
</table>

## light / import.file-overwritten

SSIM 0.5782

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.file-overwritten.webp" width="480" alt="mock light import.file-overwritten"></td>
<td><img src="app-captures/light/import.file-overwritten.webp" width="480" alt="app light import.file-overwritten"></td>
</tr>
</table>

## light / hi.import.file-transactions

SSIM 0.5783

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.import.file-transactions.webp" width="480" alt="mock light hi.import.file-transactions"></td>
<td><img src="app-captures/light/hi.import.file-transactions.webp" width="480" alt="app light hi.import.file-transactions"></td>
</tr>
</table>

## light / import.checked-clean

SSIM 0.5785

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.checked-clean.webp" width="480" alt="mock light import.checked-clean"></td>
<td><img src="app-captures/light/import.checked-clean.webp" width="480" alt="app light import.checked-clean"></td>
</tr>
</table>

## light / audit.default

SSIM 0.5795

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/audit.default.webp" width="480" alt="mock light audit.default"></td>
<td><img src="app-captures/light/audit.default.webp" width="480" alt="app light audit.default"></td>
</tr>
</table>

## dark / import.file-error

SSIM 0.5795

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.file-error.webp" width="480" alt="mock dark import.file-error"></td>
<td><img src="app-captures/dark/import.file-error.webp" width="480" alt="app dark import.file-error"></td>
</tr>
</table>

## hc / party-docs.wording

SSIM 0.5802

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/party-docs.wording.webp" width="480" alt="mock hc party-docs.wording"></td>
<td><img src="app-captures/hc/party-docs.wording.webp" width="480" alt="app hc party-docs.wording"></td>
</tr>
</table>

## hc / hi.balance-sheet.default

SSIM 0.5807

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.balance-sheet.default.webp" width="480" alt="mock hc hi.balance-sheet.default"></td>
<td><img src="app-captures/hc/hi.balance-sheet.default.webp" width="480" alt="app hc hi.balance-sheet.default"></td>
</tr>
</table>

## hc / trial-balance.loading

SSIM 0.5809

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/trial-balance.loading.webp" width="480" alt="mock hc trial-balance.loading"></td>
<td><img src="app-captures/hc/trial-balance.loading.webp" width="480" alt="app hc trial-balance.loading"></td>
</tr>
</table>

## light / gst.unpaid-bills-no-filing

SSIM 0.5811

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.unpaid-bills-no-filing.webp" width="480" alt="mock light gst.unpaid-bills-no-filing"></td>
<td><img src="app-captures/light/gst.unpaid-bills-no-filing.webp" width="480" alt="app light gst.unpaid-bills-no-filing"></td>
</tr>
</table>

## hc / budget-columns.group

SSIM 0.5819

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budget-columns.group.webp" width="480" alt="mock hc budget-columns.group"></td>
<td><img src="app-captures/hc/budget-columns.group.webp" width="480" alt="app hc budget-columns.group"></td>
</tr>
</table>

## hc / review.default

SSIM 0.5820

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/review.default.webp" width="480" alt="mock hc review.default"></td>
<td><img src="app-captures/hc/review.default.webp" width="480" alt="app hc review.default"></td>
</tr>
</table>

## hc / hi.masters.ledgers

SSIM 0.5822

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.masters.ledgers.webp" width="480" alt="mock hc hi.masters.ledgers"></td>
<td><img src="app-captures/hc/hi.masters.ledgers.webp" width="480" alt="app hc hi.masters.ledgers"></td>
</tr>
</table>

## hc / payroll.salary-copy

SSIM 0.5825

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.salary-copy.webp" width="480" alt="mock hc payroll.salary-copy"></td>
<td><img src="app-captures/hc/payroll.salary-copy.webp" width="480" alt="app hc payroll.salary-copy"></td>
</tr>
</table>

## light / budget-columns.as-at-group

SSIM 0.5829

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budget-columns.as-at-group.webp" width="480" alt="mock light budget-columns.as-at-group"></td>
<td><img src="app-captures/light/budget-columns.as-at-group.webp" width="480" alt="app light budget-columns.as-at-group"></td>
</tr>
</table>

## hc / balance-sheet.voucher-irn-cancelled

SSIM 0.5832

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-irn-cancelled.webp" width="480" alt="mock hc balance-sheet.voucher-irn-cancelled"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-irn-cancelled.webp" width="480" alt="app hc balance-sheet.voucher-irn-cancelled"></td>
</tr>
</table>

## dark / import.print-preview

SSIM 0.5836

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.print-preview.webp" width="480" alt="mock dark import.print-preview"></td>
<td><img src="app-captures/dark/import.print-preview.webp" width="480" alt="app dark import.print-preview"></td>
</tr>
</table>

## light / import.file-backed-up

SSIM 0.5845

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.file-backed-up.webp" width="480" alt="mock light import.file-backed-up"></td>
<td><img src="app-captures/light/import.file-backed-up.webp" width="480" alt="app light import.file-backed-up"></td>
</tr>
</table>

## dark / hi.import.file-masters

SSIM 0.5847

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.import.file-masters.webp" width="480" alt="mock dark hi.import.file-masters"></td>
<td><img src="app-captures/dark/hi.import.file-masters.webp" width="480" alt="app dark hi.import.file-masters"></td>
</tr>
</table>

## light / import.checked

SSIM 0.5848

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.checked.webp" width="480" alt="mock light import.checked"></td>
<td><img src="app-captures/light/import.checked.webp" width="480" alt="app light import.checked"></td>
</tr>
</table>

## hc / ai.quick-entry.accepted

SSIM 0.5850

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.quick-entry.accepted.webp" width="480" alt="mock hc ai.quick-entry.accepted"></td>
<td><img src="app-captures/hc/ai.quick-entry.accepted.webp" width="480" alt="app hc ai.quick-entry.accepted"></td>
</tr>
</table>

## dark / tds.statement-abroad

SSIM 0.5854

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.statement-abroad.webp" width="480" alt="mock dark tds.statement-abroad"></td>
<td><img src="app-captures/dark/tds.statement-abroad.webp" width="480" alt="app dark tds.statement-abroad"></td>
</tr>
</table>

## light / tds.statement-abroad

SSIM 0.5857

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.statement-abroad.webp" width="480" alt="mock light tds.statement-abroad"></td>
<td><img src="app-captures/light/tds.statement-abroad.webp" width="480" alt="app light tds.statement-abroad"></td>
</tr>
</table>

## hc / stock-journal.manufacture

SSIM 0.5858

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.manufacture.webp" width="480" alt="mock hc stock-journal.manufacture"></td>
<td><img src="app-captures/hc/stock-journal.manufacture.webp" width="480" alt="app hc stock-journal.manufacture"></td>
</tr>
</table>

## light / ai.review.default

SSIM 0.5859

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.review.default.webp" width="480" alt="mock light ai.review.default"></td>
<td><img src="app-captures/light/ai.review.default.webp" width="480" alt="app light ai.review.default"></td>
</tr>
</table>

## hc / balance-sheet.voucher-price-level

SSIM 0.5859

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-price-level.webp" width="480" alt="mock hc balance-sheet.voucher-price-level"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-price-level.webp" width="480" alt="app hc balance-sheet.voucher-price-level"></td>
</tr>
</table>

## light / einvoice.exported-cancel

SSIM 0.5860

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/einvoice.exported-cancel.webp" width="480" alt="mock light einvoice.exported-cancel"></td>
<td><img src="app-captures/light/einvoice.exported-cancel.webp" width="480" alt="app light einvoice.exported-cancel"></td>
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

## dark / import.file-imported

SSIM 0.5869

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.file-imported.webp" width="480" alt="mock dark import.file-imported"></td>
<td><img src="app-captures/dark/import.file-imported.webp" width="480" alt="app dark import.file-imported"></td>
</tr>
</table>

## hc / purchase.validation-error

SSIM 0.5871

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/purchase.validation-error.webp" width="480" alt="mock hc purchase.validation-error"></td>
<td><img src="app-captures/hc/purchase.validation-error.webp" width="480" alt="app hc purchase.validation-error"></td>
</tr>
</table>

## hc / sales-invoice.item-list

SSIM 0.5877

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.item-list.webp" width="480" alt="mock hc sales-invoice.item-list"></td>
<td><img src="app-captures/hc/sales-invoice.item-list.webp" width="480" alt="app hc sales-invoice.item-list"></td>
</tr>
</table>

## light / einvoice.bulk-imported

SSIM 0.5883

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/einvoice.bulk-imported.webp" width="480" alt="mock light einvoice.bulk-imported"></td>
<td><img src="app-captures/light/einvoice.bulk-imported.webp" width="480" alt="app light einvoice.bulk-imported"></td>
</tr>
</table>

## hc / payroll.settings-view

SSIM 0.5887

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.settings-view.webp" width="480" alt="mock hc payroll.settings-view"></td>
<td><img src="app-captures/hc/payroll.settings-view.webp" width="480" alt="app hc payroll.settings-view"></td>
</tr>
</table>

## light / gst.gstr3b

SSIM 0.5892

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.gstr3b.webp" width="480" alt="mock light gst.gstr3b"></td>
<td><img src="app-captures/light/gst.gstr3b.webp" width="480" alt="app light gst.gstr3b"></td>
</tr>
</table>

## hc / payroll.salary-tax-pay

SSIM 0.5899

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.salary-tax-pay.webp" width="480" alt="mock hc payroll.salary-tax-pay"></td>
<td><img src="app-captures/hc/payroll.salary-tax-pay.webp" width="480" alt="app hc payroll.salary-tax-pay"></td>
</tr>
</table>

## hc / balance-sheet.voucher-ewb-cancel

SSIM 0.5902

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-ewb-cancel.webp" width="480" alt="mock hc balance-sheet.voucher-ewb-cancel"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-ewb-cancel.webp" width="480" alt="app hc balance-sheet.voucher-ewb-cancel"></td>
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

## hc / sales-invoice.cost-category-pick

SSIM 0.5906

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.cost-category-pick.webp" width="480" alt="mock hc sales-invoice.cost-category-pick"></td>
<td><img src="app-captures/hc/sales-invoice.cost-category-pick.webp" width="480" alt="app hc sales-invoice.cost-category-pick"></td>
</tr>
</table>

## hc / payment.advance-tds-below

SSIM 0.5908

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payment.advance-tds-below.webp" width="480" alt="mock hc payment.advance-tds-below"></td>
<td><img src="app-captures/hc/payment.advance-tds-below.webp" width="480" alt="app hc payment.advance-tds-below"></td>
</tr>
</table>

## hc / payroll.salary-tax-pay-no-mode

SSIM 0.5909

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.salary-tax-pay-no-mode.webp" width="480" alt="mock hc payroll.salary-tax-pay-no-mode"></td>
<td><img src="app-captures/hc/payroll.salary-tax-pay-no-mode.webp" width="480" alt="app hc payroll.salary-tax-pay-no-mode"></td>
</tr>
</table>

## hc / import.print-preview

SSIM 0.5909

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.print-preview.webp" width="480" alt="mock hc import.print-preview"></td>
<td><img src="app-captures/hc/import.print-preview.webp" width="480" alt="app hc import.print-preview"></td>
</tr>
</table>

## hc / payment.advance-tds

SSIM 0.5909

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payment.advance-tds.webp" width="480" alt="mock hc payment.advance-tds"></td>
<td><img src="app-captures/hc/payment.advance-tds.webp" width="480" alt="app hc payment.advance-tds"></td>
</tr>
</table>

## light / sales-invoice.forex-bills

SSIM 0.5911

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.forex-bills.webp" width="480" alt="mock light sales-invoice.forex-bills"></td>
<td><img src="app-captures/light/sales-invoice.forex-bills.webp" width="480" alt="app light sales-invoice.forex-bills"></td>
</tr>
</table>

## hc / home.host-sign-in

SSIM 0.5913

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.host-sign-in.webp" width="480" alt="mock hc home.host-sign-in"></td>
<td><img src="app-captures/hc/home.host-sign-in.webp" width="480" alt="app hc home.host-sign-in"></td>
</tr>
</table>

## hc / bank.brs-exported

SSIM 0.5913

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank.brs-exported.webp" width="480" alt="mock hc bank.brs-exported"></td>
<td><img src="app-captures/hc/bank.brs-exported.webp" width="480" alt="app hc bank.brs-exported"></td>
</tr>
</table>

## hc / payroll.salary-edit

SSIM 0.5913

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.salary-edit.webp" width="480" alt="mock hc payroll.salary-edit"></td>
<td><img src="app-captures/hc/payroll.salary-edit.webp" width="480" alt="app hc payroll.salary-edit"></td>
</tr>
</table>

## light / ai.purchase-bill.needs-review

SSIM 0.5914

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.purchase-bill.needs-review.webp" width="480" alt="mock light ai.purchase-bill.needs-review"></td>
<td><img src="app-captures/light/ai.purchase-bill.needs-review.webp" width="480" alt="app light ai.purchase-bill.needs-review"></td>
</tr>
</table>

## light / payroll.salary-copy

SSIM 0.5916

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.salary-copy.webp" width="480" alt="mock light payroll.salary-copy"></td>
<td><img src="app-captures/light/payroll.salary-copy.webp" width="480" alt="app light payroll.salary-copy"></td>
</tr>
</table>

## dark / hi.import.file-backed-up

SSIM 0.5918

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.import.file-backed-up.webp" width="480" alt="mock dark hi.import.file-backed-up"></td>
<td><img src="app-captures/dark/hi.import.file-backed-up.webp" width="480" alt="app dark hi.import.file-backed-up"></td>
</tr>
</table>

## dark / payroll.form138-refused

SSIM 0.5919

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.form138-refused.webp" width="480" alt="mock dark payroll.form138-refused"></td>
<td><img src="app-captures/dark/payroll.form138-refused.webp" width="480" alt="app dark payroll.form138-refused"></td>
</tr>
</table>

## dark / gst.unpaid-bills-no-filing

SSIM 0.5921

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.unpaid-bills-no-filing.webp" width="480" alt="mock dark gst.unpaid-bills-no-filing"></td>
<td><img src="app-captures/dark/gst.unpaid-bills-no-filing.webp" width="480" alt="app dark gst.unpaid-bills-no-filing"></td>
</tr>
</table>

## hc / balance-sheet.voucher-ewb-extend

SSIM 0.5922

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-ewb-extend.webp" width="480" alt="mock hc balance-sheet.voucher-ewb-extend"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-ewb-extend.webp" width="480" alt="app hc balance-sheet.voucher-ewb-extend"></td>
</tr>
</table>

## hc / payroll.salary-tax-pay-loading

SSIM 0.5923

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.salary-tax-pay-loading.webp" width="480" alt="mock hc payroll.salary-tax-pay-loading"></td>
<td><img src="app-captures/hc/payroll.salary-tax-pay-loading.webp" width="480" alt="app hc payroll.salary-tax-pay-loading"></td>
</tr>
</table>

## light / hi.import.file-masters

SSIM 0.5926

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.import.file-masters.webp" width="480" alt="mock light hi.import.file-masters"></td>
<td><img src="app-captures/light/hi.import.file-masters.webp" width="480" alt="app light hi.import.file-masters"></td>
</tr>
</table>

## dark / tds.statement

SSIM 0.5927

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.statement.webp" width="480" alt="mock dark tds.statement"></td>
<td><img src="app-captures/dark/tds.statement.webp" width="480" alt="app dark tds.statement"></td>
</tr>
</table>

## hc / gst.gstr1-correction

SSIM 0.5928

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.gstr1-correction.webp" width="480" alt="mock hc gst.gstr1-correction"></td>
<td><img src="app-captures/hc/gst.gstr1-correction.webp" width="480" alt="app hc gst.gstr1-correction"></td>
</tr>
</table>

## hc / bom.validation-error

SSIM 0.5930

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bom.validation-error.webp" width="480" alt="mock hc bom.validation-error"></td>
<td><img src="app-captures/hc/bom.validation-error.webp" width="480" alt="app hc bom.validation-error"></td>
</tr>
</table>

## hc / backup.default

SSIM 0.5931

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.default.webp" width="480" alt="mock hc backup.default"></td>
<td><img src="app-captures/hc/backup.default.webp" width="480" alt="app hc backup.default"></td>
</tr>
</table>

## light / import.print-preview

SSIM 0.5931

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.print-preview.webp" width="480" alt="mock light import.print-preview"></td>
<td><img src="app-captures/light/import.print-preview.webp" width="480" alt="app light import.print-preview"></td>
</tr>
</table>

## hc / stock-journal.manufacture-unsupported

SSIM 0.5932

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.manufacture-unsupported.webp" width="480" alt="mock hc stock-journal.manufacture-unsupported"></td>
<td><img src="app-captures/hc/stock-journal.manufacture-unsupported.webp" width="480" alt="app hc stock-journal.manufacture-unsupported"></td>
</tr>
</table>

## hc / import.checking

SSIM 0.5941

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.checking.webp" width="480" alt="mock hc import.checking"></td>
<td><img src="app-captures/hc/import.checking.webp" width="480" alt="app hc import.checking"></td>
</tr>
</table>

## light / ratio-analysis.default

SSIM 0.5942

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ratio-analysis.default.webp" width="480" alt="mock light ratio-analysis.default"></td>
<td><img src="app-captures/light/ratio-analysis.default.webp" width="480" alt="app light ratio-analysis.default"></td>
</tr>
</table>

## light / payroll.salary-tax-pay

SSIM 0.5943

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.salary-tax-pay.webp" width="480" alt="mock light payroll.salary-tax-pay"></td>
<td><img src="app-captures/light/payroll.salary-tax-pay.webp" width="480" alt="app light payroll.salary-tax-pay"></td>
</tr>
</table>

## hc / ai.ask.result

SSIM 0.5943

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.ask.result.webp" width="480" alt="mock hc ai.ask.result"></td>
<td><img src="app-captures/hc/ai.ask.result.webp" width="480" alt="app hc ai.ask.result"></td>
</tr>
</table>

## light / import.file-imported

SSIM 0.5946

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.file-imported.webp" width="480" alt="mock light import.file-imported"></td>
<td><img src="app-captures/light/import.file-imported.webp" width="480" alt="app light import.file-imported"></td>
</tr>
</table>

## light / payroll.salary-tax-pay-no-mode

SSIM 0.5948

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.salary-tax-pay-no-mode.webp" width="480" alt="mock light payroll.salary-tax-pay-no-mode"></td>
<td><img src="app-captures/light/payroll.salary-tax-pay-no-mode.webp" width="480" alt="app light payroll.salary-tax-pay-no-mode"></td>
</tr>
</table>

## dark / trial-balance.daily

SSIM 0.5950

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/trial-balance.daily.webp" width="480" alt="mock dark trial-balance.daily"></td>
<td><img src="app-captures/dark/trial-balance.daily.webp" width="480" alt="app dark trial-balance.daily"></td>
</tr>
</table>

## hc / home.theme-menu

SSIM 0.5950

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.theme-menu.webp" width="480" alt="mock hc home.theme-menu"></td>
<td><img src="app-captures/hc/home.theme-menu.webp" width="480" alt="app hc home.theme-menu"></td>
</tr>
</table>

## light / einvoice.exported

SSIM 0.5953

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/einvoice.exported.webp" width="480" alt="mock light einvoice.exported"></td>
<td><img src="app-captures/light/einvoice.exported.webp" width="480" alt="app light einvoice.exported"></td>
</tr>
</table>

## light / payroll.form138-refused

SSIM 0.5956

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.form138-refused.webp" width="480" alt="mock light payroll.form138-refused"></td>
<td><img src="app-captures/light/payroll.form138-refused.webp" width="480" alt="app light payroll.form138-refused"></td>
</tr>
</table>

## hc / ai.quick-entry.unknown-ledger

SSIM 0.5956

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.quick-entry.unknown-ledger.webp" width="480" alt="mock hc ai.quick-entry.unknown-ledger"></td>
<td><img src="app-captures/hc/ai.quick-entry.unknown-ledger.webp" width="480" alt="app hc ai.quick-entry.unknown-ledger"></td>
</tr>
</table>

## hc / tds.tcs-details

SSIM 0.5959

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.tcs-details.webp" width="480" alt="mock hc tds.tcs-details"></td>
<td><img src="app-captures/hc/tds.tcs-details.webp" width="480" alt="app hc tds.tcs-details"></td>
</tr>
</table>

## dark / payroll.pay-head-list

SSIM 0.5960

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.pay-head-list.webp" width="480" alt="mock dark payroll.pay-head-list"></td>
<td><img src="app-captures/dark/payroll.pay-head-list.webp" width="480" alt="app dark payroll.pay-head-list"></td>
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

## light / payroll.salary-tax-pay-loading

SSIM 0.5963

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.salary-tax-pay-loading.webp" width="480" alt="mock light payroll.salary-tax-pay-loading"></td>
<td><img src="app-captures/light/payroll.salary-tax-pay-loading.webp" width="480" alt="app light payroll.salary-tax-pay-loading"></td>
</tr>
</table>

## light / bank.default

SSIM 0.5963

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank.default.webp" width="480" alt="mock light bank.default"></td>
<td><img src="app-captures/light/bank.default.webp" width="480" alt="app light bank.default"></td>
</tr>
</table>

## light / bank.offline-ai

SSIM 0.5963

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank.offline-ai.webp" width="480" alt="mock light bank.offline-ai"></td>
<td><img src="app-captures/light/bank.offline-ai.webp" width="480" alt="app light bank.offline-ai"></td>
</tr>
</table>

## light / import.file-missing-choice

SSIM 0.5965

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.file-missing-choice.webp" width="480" alt="mock light import.file-missing-choice"></td>
<td><img src="app-captures/light/import.file-missing-choice.webp" width="480" alt="app light import.file-missing-choice"></td>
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

## hc / import.running

SSIM 0.5966

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.running.webp" width="480" alt="mock hc import.running"></td>
<td><img src="app-captures/hc/import.running.webp" width="480" alt="app hc import.running"></td>
</tr>
</table>

## hc / payment.cost-centres

SSIM 0.5969

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payment.cost-centres.webp" width="480" alt="mock hc payment.cost-centres"></td>
<td><img src="app-captures/hc/payment.cost-centres.webp" width="480" alt="app hc payment.cost-centres"></td>
</tr>
</table>

## light / sales-invoice.alter-forex

SSIM 0.5972

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.alter-forex.webp" width="480" alt="mock light sales-invoice.alter-forex"></td>
<td><img src="app-captures/light/sales-invoice.alter-forex.webp" width="480" alt="app light sales-invoice.alter-forex"></td>
</tr>
</table>

## hc / balance-sheet.voucher-ewb-partb

SSIM 0.5988

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-ewb-partb.webp" width="480" alt="mock hc balance-sheet.voucher-ewb-partb"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-ewb-partb.webp" width="480" alt="app hc balance-sheet.voucher-ewb-partb"></td>
</tr>
</table>

## hc / gst-registrations.recorded

SSIM 0.5988

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst-registrations.recorded.webp" width="480" alt="mock hc gst-registrations.recorded"></td>
<td><img src="app-captures/hc/gst-registrations.recorded.webp" width="480" alt="app hc gst-registrations.recorded"></td>
</tr>
</table>

## hc / company.refused

SSIM 0.5990

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/company.refused.webp" width="480" alt="mock hc company.refused"></td>
<td><img src="app-captures/hc/company.refused.webp" width="480" alt="app hc company.refused"></td>
</tr>
</table>

## dark / budget-columns.as-at-group

SSIM 0.5991

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budget-columns.as-at-group.webp" width="480" alt="mock dark budget-columns.as-at-group"></td>
<td><img src="app-captures/dark/budget-columns.as-at-group.webp" width="480" alt="app dark budget-columns.as-at-group"></td>
</tr>
</table>

## hc / ai.ai-settings.cloud-edit

SSIM 0.5991

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.ai-settings.cloud-edit.webp" width="480" alt="mock hc ai.ai-settings.cloud-edit"></td>
<td><img src="app-captures/hc/ai.ai-settings.cloud-edit.webp" width="480" alt="app hc ai.ai-settings.cloud-edit"></td>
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

## hc / price-list.validation-error

SSIM 0.5992

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/price-list.validation-error.webp" width="480" alt="mock hc price-list.validation-error"></td>
<td><img src="app-captures/hc/price-list.validation-error.webp" width="480" alt="app hc price-list.validation-error"></td>
</tr>
</table>

## light / payroll.salary-edit

SSIM 0.5995

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.salary-edit.webp" width="480" alt="mock light payroll.salary-edit"></td>
<td><img src="app-captures/light/payroll.salary-edit.webp" width="480" alt="app light payroll.salary-edit"></td>
</tr>
</table>

## light / payroll.form138

SSIM 0.5997

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.form138.webp" width="480" alt="mock light payroll.form138"></td>
<td><img src="app-captures/light/payroll.form138.webp" width="480" alt="app light payroll.form138"></td>
</tr>
</table>

## dark / gst.gstr3b

SSIM 0.5998

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.gstr3b.webp" width="480" alt="mock dark gst.gstr3b"></td>
<td><img src="app-captures/dark/gst.gstr3b.webp" width="480" alt="app dark gst.gstr3b"></td>
</tr>
</table>

## hc / home.ai-off

SSIM 0.5999

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.ai-off.webp" width="480" alt="mock hc home.ai-off"></td>
<td><img src="app-captures/hc/home.ai-off.webp" width="480" alt="app hc home.ai-off"></td>
</tr>
</table>

## hc / home.default

SSIM 0.5999

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.default.webp" width="480" alt="mock hc home.default"></td>
<td><img src="app-captures/hc/home.default.webp" width="480" alt="app hc home.default"></td>
</tr>
</table>

## light / tds.statement-written

SSIM 0.6004

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.statement-written.webp" width="480" alt="mock light tds.statement-written"></td>
<td><img src="app-captures/light/tds.statement-written.webp" width="480" alt="app light tds.statement-written"></td>
</tr>
</table>

## light / hi.import.file-backed-up

SSIM 0.6009

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.import.file-backed-up.webp" width="480" alt="mock light hi.import.file-backed-up"></td>
<td><img src="app-captures/light/hi.import.file-backed-up.webp" width="480" alt="app light hi.import.file-backed-up"></td>
</tr>
</table>

## dark / payroll.salary-tax-pay

SSIM 0.6010

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.salary-tax-pay.webp" width="480" alt="mock dark payroll.salary-tax-pay"></td>
<td><img src="app-captures/dark/payroll.salary-tax-pay.webp" width="480" alt="app dark payroll.salary-tax-pay"></td>
</tr>
</table>

## hc / sales-invoice.validation-error

SSIM 0.6011

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.validation-error.webp" width="480" alt="mock hc sales-invoice.validation-error"></td>
<td><img src="app-captures/hc/sales-invoice.validation-error.webp" width="480" alt="app hc sales-invoice.validation-error"></td>
</tr>
</table>

## light / day-book.month

SSIM 0.6016

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/day-book.month.webp" width="480" alt="mock light day-book.month"></td>
<td><img src="app-captures/light/day-book.month.webp" width="480" alt="app light day-book.month"></td>
</tr>
</table>

## dark / payroll.salary-tax-pay-no-mode

SSIM 0.6016

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.salary-tax-pay-no-mode.webp" width="480" alt="mock dark payroll.salary-tax-pay-no-mode"></td>
<td><img src="app-captures/dark/payroll.salary-tax-pay-no-mode.webp" width="480" alt="app dark payroll.salary-tax-pay-no-mode"></td>
</tr>
</table>

## light / sales-invoice.price-level

SSIM 0.6018

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.price-level.webp" width="480" alt="mock light sales-invoice.price-level"></td>
<td><img src="app-captures/light/sales-invoice.price-level.webp" width="480" alt="app light sales-invoice.price-level"></td>
</tr>
</table>

## hc / payroll.form138-written

SSIM 0.6021

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.form138-written.webp" width="480" alt="mock hc payroll.form138-written"></td>
<td><img src="app-captures/hc/payroll.form138-written.webp" width="480" alt="app hc payroll.form138-written"></td>
</tr>
</table>

## light / tds.statement-refused

SSIM 0.6024

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.statement-refused.webp" width="480" alt="mock light tds.statement-refused"></td>
<td><img src="app-captures/light/tds.statement-refused.webp" width="480" alt="app light tds.statement-refused"></td>
</tr>
</table>

## hc / payroll.statutory

SSIM 0.6028

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.statutory.webp" width="480" alt="mock hc payroll.statutory"></td>
<td><img src="app-captures/hc/payroll.statutory.webp" width="480" alt="app hc payroll.statutory"></td>
</tr>
</table>

## dark / hi.import.file-overwritten

SSIM 0.6029

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.import.file-overwritten.webp" width="480" alt="mock dark hi.import.file-overwritten"></td>
<td><img src="app-captures/dark/hi.import.file-overwritten.webp" width="480" alt="app dark hi.import.file-overwritten"></td>
</tr>
</table>

## light / balance-sheet.provisional

SSIM 0.6032

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.provisional.webp" width="480" alt="mock light balance-sheet.provisional"></td>
<td><img src="app-captures/light/balance-sheet.provisional.webp" width="480" alt="app light balance-sheet.provisional"></td>
</tr>
</table>

## dark / import.no-company

SSIM 0.6033

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.no-company.webp" width="480" alt="mock dark import.no-company"></td>
<td><img src="app-captures/dark/import.no-company.webp" width="480" alt="app dark import.no-company"></td>
</tr>
</table>

## hc / keys.standard

SSIM 0.6034

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/keys.standard.webp" width="480" alt="mock hc keys.standard"></td>
<td><img src="app-captures/hc/keys.standard.webp" width="480" alt="app hc keys.standard"></td>
</tr>
</table>

## hc / balance-sheet.voucher

SSIM 0.6037

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher.webp" width="480" alt="mock hc balance-sheet.voucher"></td>
<td><img src="app-captures/hc/balance-sheet.voucher.webp" width="480" alt="app hc balance-sheet.voucher"></td>
</tr>
</table>

## hc / gst.gstr1-quarterly

SSIM 0.6037

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.gstr1-quarterly.webp" width="480" alt="mock hc gst.gstr1-quarterly"></td>
<td><img src="app-captures/hc/gst.gstr1-quarterly.webp" width="480" alt="app hc gst.gstr1-quarterly"></td>
</tr>
</table>

## dark / payroll.form138

SSIM 0.6038

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.form138.webp" width="480" alt="mock dark payroll.form138"></td>
<td><img src="app-captures/dark/payroll.form138.webp" width="480" alt="app dark payroll.form138"></td>
</tr>
</table>

## dark / einvoice.exported-cancel

SSIM 0.6039

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/einvoice.exported-cancel.webp" width="480" alt="mock dark einvoice.exported-cancel"></td>
<td><img src="app-captures/dark/einvoice.exported-cancel.webp" width="480" alt="app dark einvoice.exported-cancel"></td>
</tr>
</table>

## light / einvoice.export-cancel

SSIM 0.6040

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/einvoice.export-cancel.webp" width="480" alt="mock light einvoice.export-cancel"></td>
<td><img src="app-captures/light/einvoice.export-cancel.webp" width="480" alt="app light einvoice.export-cancel"></td>
</tr>
</table>

## hc / sales-invoice.period-locked

SSIM 0.6046

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.period-locked.webp" width="480" alt="mock hc sales-invoice.period-locked"></td>
<td><img src="app-captures/hc/sales-invoice.period-locked.webp" width="480" alt="app hc sales-invoice.period-locked"></td>
</tr>
</table>

## hc / gst.gstr1

SSIM 0.6046

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.gstr1.webp" width="480" alt="mock hc gst.gstr1"></td>
<td><img src="app-captures/hc/gst.gstr1.webp" width="480" alt="app hc gst.gstr1"></td>
</tr>
</table>

## dark / sales-invoice.forex-bills

SSIM 0.6055

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.forex-bills.webp" width="480" alt="mock dark sales-invoice.forex-bills"></td>
<td><img src="app-captures/dark/sales-invoice.forex-bills.webp" width="480" alt="app dark sales-invoice.forex-bills"></td>
</tr>
</table>

## dark / payroll.salary-tax-pay-loading

SSIM 0.6057

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.salary-tax-pay-loading.webp" width="480" alt="mock dark payroll.salary-tax-pay-loading"></td>
<td><img src="app-captures/dark/payroll.salary-tax-pay-loading.webp" width="480" alt="app dark payroll.salary-tax-pay-loading"></td>
</tr>
</table>

## light / gst.unpaid-bills-due

SSIM 0.6058

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.unpaid-bills-due.webp" width="480" alt="mock light gst.unpaid-bills-due"></td>
<td><img src="app-captures/light/gst.unpaid-bills-due.webp" width="480" alt="app light gst.unpaid-bills-due"></td>
</tr>
</table>

## hc / sales-invoice.mode-list

SSIM 0.6061

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.mode-list.webp" width="480" alt="mock hc sales-invoice.mode-list"></td>
<td><img src="app-captures/hc/sales-invoice.mode-list.webp" width="480" alt="app hc sales-invoice.mode-list"></td>
</tr>
</table>

## hc / masters.items

SSIM 0.6062

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.items.webp" width="480" alt="mock hc masters.items"></td>
<td><img src="app-captures/hc/masters.items.webp" width="480" alt="app hc masters.items"></td>
</tr>
</table>

## light / gst.unpaid-bills

SSIM 0.6063

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.unpaid-bills.webp" width="480" alt="mock light gst.unpaid-bills"></td>
<td><img src="app-captures/light/gst.unpaid-bills.webp" width="480" alt="app light gst.unpaid-bills"></td>
</tr>
</table>

## light / hi.import.file-overwritten

SSIM 0.6065

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.import.file-overwritten.webp" width="480" alt="mock light hi.import.file-overwritten"></td>
<td><img src="app-captures/light/hi.import.file-overwritten.webp" width="480" alt="app light hi.import.file-overwritten"></td>
</tr>
</table>

## light / masters.ledgers

SSIM 0.6065

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.ledgers.webp" width="480" alt="mock light masters.ledgers"></td>
<td><img src="app-captures/light/masters.ledgers.webp" width="480" alt="app light masters.ledgers"></td>
</tr>
</table>

## hc / sales-invoice.export-port-error

SSIM 0.6068

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.export-port-error.webp" width="480" alt="mock hc sales-invoice.export-port-error"></td>
<td><img src="app-captures/hc/sales-invoice.export-port-error.webp" width="480" alt="app hc sales-invoice.export-port-error"></td>
</tr>
</table>

## hc / security.level

SSIM 0.6072

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.level.webp" width="480" alt="mock hc security.level"></td>
<td><img src="app-captures/hc/security.level.webp" width="480" alt="app hc security.level"></td>
</tr>
</table>

## dark / hi.import.file-imported

SSIM 0.6076

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.import.file-imported.webp" width="480" alt="mock dark hi.import.file-imported"></td>
<td><img src="app-captures/dark/hi.import.file-imported.webp" width="480" alt="app dark hi.import.file-imported"></td>
</tr>
</table>

## dark / trial-balance.monthly

SSIM 0.6077

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/trial-balance.monthly.webp" width="480" alt="mock dark trial-balance.monthly"></td>
<td><img src="app-captures/dark/trial-balance.monthly.webp" width="480" alt="app dark trial-balance.monthly"></td>
</tr>
</table>

## light / einvoice.export

SSIM 0.6079

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/einvoice.export.webp" width="480" alt="mock light einvoice.export"></td>
<td><img src="app-captures/light/einvoice.export.webp" width="480" alt="app light einvoice.export"></td>
</tr>
</table>

## hc / ca.sheet-all-companies

SSIM 0.6080

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ca.sheet-all-companies.webp" width="480" alt="mock hc ca.sheet-all-companies"></td>
<td><img src="app-captures/hc/ca.sheet-all-companies.webp" width="480" alt="app hc ca.sheet-all-companies"></td>
</tr>
</table>

## light / payroll.salary-refused

SSIM 0.6081

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.salary-refused.webp" width="480" alt="mock light payroll.salary-refused"></td>
<td><img src="app-captures/light/payroll.salary-refused.webp" width="480" alt="app light payroll.salary-refused"></td>
</tr>
</table>

## dark / sales-invoice.price-level

SSIM 0.6082

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.price-level.webp" width="480" alt="mock dark sales-invoice.price-level"></td>
<td><img src="app-captures/dark/sales-invoice.price-level.webp" width="480" alt="app dark sales-invoice.price-level"></td>
</tr>
</table>

## hc / keys.standard-in-use

SSIM 0.6083

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/keys.standard-in-use.webp" width="480" alt="mock hc keys.standard-in-use"></td>
<td><img src="app-captures/hc/keys.standard-in-use.webp" width="480" alt="app hc keys.standard-in-use"></td>
</tr>
</table>

## light / sales-invoice.save-confirm

SSIM 0.6087

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.save-confirm.webp" width="480" alt="mock light sales-invoice.save-confirm"></td>
<td><img src="app-captures/light/sales-invoice.save-confirm.webp" width="480" alt="app light sales-invoice.save-confirm"></td>
</tr>
</table>

## dark / hi.import.file-error

SSIM 0.6091

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.import.file-error.webp" width="480" alt="mock dark hi.import.file-error"></td>
<td><img src="app-captures/dark/hi.import.file-error.webp" width="480" alt="app dark hi.import.file-error"></td>
</tr>
</table>

## light / import.failed

SSIM 0.6098

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.failed.webp" width="480" alt="mock light import.failed"></td>
<td><img src="app-captures/light/import.failed.webp" width="480" alt="app light import.failed"></td>
</tr>
</table>

## hc / payroll.salary-challan

SSIM 0.6098

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.salary-challan.webp" width="480" alt="mock hc payroll.salary-challan"></td>
<td><img src="app-captures/hc/payroll.salary-challan.webp" width="480" alt="app hc payroll.salary-challan"></td>
</tr>
</table>

## hc / audit.loading

SSIM 0.6100

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/audit.loading.webp" width="480" alt="mock hc audit.loading"></td>
<td><img src="app-captures/hc/audit.loading.webp" width="480" alt="app hc audit.loading"></td>
</tr>
</table>

## dark / import.failed

SSIM 0.6102

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.failed.webp" width="480" alt="mock dark import.failed"></td>
<td><img src="app-captures/dark/import.failed.webp" width="480" alt="app dark import.failed"></td>
</tr>
</table>

## light / bank.create-voucher

SSIM 0.6103

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank.create-voucher.webp" width="480" alt="mock light bank.create-voucher"></td>
<td><img src="app-captures/light/bank.create-voucher.webp" width="480" alt="app light bank.create-voucher"></td>
</tr>
</table>

## light / bank.rules

SSIM 0.6106

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank.rules.webp" width="480" alt="mock light bank.rules"></td>
<td><img src="app-captures/light/bank.rules.webp" width="480" alt="app light bank.rules"></td>
</tr>
</table>

## light / ai.ai-settings.local-downloading

SSIM 0.6111

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.ai-settings.local-downloading.webp" width="480" alt="mock light ai.ai-settings.local-downloading"></td>
<td><img src="app-captures/light/ai.ai-settings.local-downloading.webp" width="480" alt="app light ai.ai-settings.local-downloading"></td>
</tr>
</table>

## light / bank.ai-suggestions

SSIM 0.6113

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank.ai-suggestions.webp" width="480" alt="mock light bank.ai-suggestions"></td>
<td><img src="app-captures/light/bank.ai-suggestions.webp" width="480" alt="app light bank.ai-suggestions"></td>
</tr>
</table>

## light / hi.import.file-error

SSIM 0.6117

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.import.file-error.webp" width="480" alt="mock light hi.import.file-error"></td>
<td><img src="app-captures/light/hi.import.file-error.webp" width="480" alt="app light hi.import.file-error"></td>
</tr>
</table>

## dark / einvoice.export-cancel

SSIM 0.6119

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/einvoice.export-cancel.webp" width="480" alt="mock dark einvoice.export-cancel"></td>
<td><img src="app-captures/dark/einvoice.export-cancel.webp" width="480" alt="app dark einvoice.export-cancel"></td>
</tr>
</table>

## dark / sales-invoice.alter-forex

SSIM 0.6121

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.alter-forex.webp" width="480" alt="mock dark sales-invoice.alter-forex"></td>
<td><img src="app-captures/dark/sales-invoice.alter-forex.webp" width="480" alt="app dark sales-invoice.alter-forex"></td>
</tr>
</table>

## dark / gst.unpaid-bills-due

SSIM 0.6124

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.unpaid-bills-due.webp" width="480" alt="mock dark gst.unpaid-bills-due"></td>
<td><img src="app-captures/dark/gst.unpaid-bills-due.webp" width="480" alt="app dark gst.unpaid-bills-due"></td>
</tr>
</table>

## dark / hi.bank.default

SSIM 0.6125

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.bank.default.webp" width="480" alt="mock dark hi.bank.default"></td>
<td><img src="app-captures/dark/hi.bank.default.webp" width="480" alt="app dark hi.bank.default"></td>
</tr>
</table>

## light / ai.ai-settings.local-ready

SSIM 0.6125

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.ai-settings.local-ready.webp" width="480" alt="mock light ai.ai-settings.local-ready"></td>
<td><img src="app-captures/light/ai.ai-settings.local-ready.webp" width="480" alt="app light ai.ai-settings.local-ready"></td>
</tr>
</table>

## dark / payroll.salary-copy

SSIM 0.6126

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.salary-copy.webp" width="480" alt="mock dark payroll.salary-copy"></td>
<td><img src="app-captures/dark/payroll.salary-copy.webp" width="480" alt="app dark payroll.salary-copy"></td>
</tr>
</table>

## light / bank.in-books

SSIM 0.6127

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank.in-books.webp" width="480" alt="mock light bank.in-books"></td>
<td><img src="app-captures/light/bank.in-books.webp" width="480" alt="app light bank.in-books"></td>
</tr>
</table>

## light / home.nudge-open

SSIM 0.6129

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.nudge-open.webp" width="480" alt="mock light home.nudge-open"></td>
<td><img src="app-captures/light/home.nudge-open.webp" width="480" alt="app light home.nudge-open"></td>
</tr>
</table>

## dark / gst.unpaid-bills

SSIM 0.6129

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.unpaid-bills.webp" width="480" alt="mock dark gst.unpaid-bills"></td>
<td><img src="app-captures/dark/gst.unpaid-bills.webp" width="480" alt="app dark gst.unpaid-bills"></td>
</tr>
</table>

## dark / import.file-missing-choice

SSIM 0.6133

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.file-missing-choice.webp" width="480" alt="mock dark import.file-missing-choice"></td>
<td><img src="app-captures/dark/import.file-missing-choice.webp" width="480" alt="app dark import.file-missing-choice"></td>
</tr>
</table>

## dark / day-book.print-preview

SSIM 0.6135

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/day-book.print-preview.webp" width="480" alt="mock dark day-book.print-preview"></td>
<td><img src="app-captures/dark/day-book.print-preview.webp" width="480" alt="app dark day-book.print-preview"></td>
</tr>
</table>

## light / hi.bank.default

SSIM 0.6135

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.bank.default.webp" width="480" alt="mock light hi.bank.default"></td>
<td><img src="app-captures/light/hi.bank.default.webp" width="480" alt="app light hi.bank.default"></td>
</tr>
</table>

## hc / godown-summary.detailed

SSIM 0.6141

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/godown-summary.detailed.webp" width="480" alt="mock hc godown-summary.detailed"></td>
<td><img src="app-captures/hc/godown-summary.detailed.webp" width="480" alt="app hc godown-summary.detailed"></td>
</tr>
</table>

## hc / keys.classic

SSIM 0.6142

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/keys.classic.webp" width="480" alt="mock hc keys.classic"></td>
<td><img src="app-captures/hc/keys.classic.webp" width="480" alt="app hc keys.classic"></td>
</tr>
</table>

## dark / einvoice.bulk-imported

SSIM 0.6143

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/einvoice.bulk-imported.webp" width="480" alt="mock dark einvoice.bulk-imported"></td>
<td><img src="app-captures/dark/einvoice.bulk-imported.webp" width="480" alt="app dark einvoice.bulk-imported"></td>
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

## dark / day-book.month

SSIM 0.6147

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/day-book.month.webp" width="480" alt="mock dark day-book.month"></td>
<td><img src="app-captures/dark/day-book.month.webp" width="480" alt="app dark day-book.month"></td>
</tr>
</table>

## hc / profit-and-loss.loading

SSIM 0.6148

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.loading.webp" width="480" alt="mock hc profit-and-loss.loading"></td>
<td><img src="app-captures/hc/profit-and-loss.loading.webp" width="480" alt="app hc profit-and-loss.loading"></td>
</tr>
</table>

## light / tds.statement

SSIM 0.6148

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.statement.webp" width="480" alt="mock light tds.statement"></td>
<td><img src="app-captures/light/tds.statement.webp" width="480" alt="app light tds.statement"></td>
</tr>
</table>

## hc / ca.sheet-import

SSIM 0.6151

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ca.sheet-import.webp" width="480" alt="mock hc ca.sheet-import"></td>
<td><img src="app-captures/hc/ca.sheet-import.webp" width="480" alt="app hc ca.sheet-import"></td>
</tr>
</table>

## light / hi.masters.ledgers

SSIM 0.6152

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.masters.ledgers.webp" width="480" alt="mock light hi.masters.ledgers"></td>
<td><img src="app-captures/light/hi.masters.ledgers.webp" width="480" alt="app light hi.masters.ledgers"></td>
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

## light / import.pulled-again

SSIM 0.6153

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.pulled-again.webp" width="480" alt="mock light import.pulled-again"></td>
<td><img src="app-captures/light/import.pulled-again.webp" width="480" alt="app light import.pulled-again"></td>
</tr>
</table>

## hc / masters.no-match

SSIM 0.6154

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.no-match.webp" width="480" alt="mock hc masters.no-match"></td>
<td><img src="app-captures/hc/masters.no-match.webp" width="480" alt="app hc masters.no-match"></td>
</tr>
</table>

## dark / bank.in-books

SSIM 0.6160

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.in-books.webp" width="480" alt="mock dark bank.in-books"></td>
<td><img src="app-captures/dark/bank.in-books.webp" width="480" alt="app dark bank.in-books"></td>
</tr>
</table>

## light / hi.import.file-imported

SSIM 0.6165

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.import.file-imported.webp" width="480" alt="mock light hi.import.file-imported"></td>
<td><img src="app-captures/light/hi.import.file-imported.webp" width="480" alt="app light hi.import.file-imported"></td>
</tr>
</table>

## dark / import.refused

SSIM 0.6165

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.refused.webp" width="480" alt="mock dark import.refused"></td>
<td><img src="app-captures/dark/import.refused.webp" width="480" alt="app dark import.refused"></td>
</tr>
</table>

## dark / payroll.salary-refused

SSIM 0.6166

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.salary-refused.webp" width="480" alt="mock dark payroll.salary-refused"></td>
<td><img src="app-captures/dark/payroll.salary-refused.webp" width="480" alt="app dark payroll.salary-refused"></td>
</tr>
</table>

## light / import.refused

SSIM 0.6166

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.refused.webp" width="480" alt="mock light import.refused"></td>
<td><img src="app-captures/light/import.refused.webp" width="480" alt="app light import.refused"></td>
</tr>
</table>

## hc / hi.gst.gstr1

SSIM 0.6166

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.gst.gstr1.webp" width="480" alt="mock hc hi.gst.gstr1"></td>
<td><img src="app-captures/hc/hi.gst.gstr1.webp" width="480" alt="app hc hi.gst.gstr1"></td>
</tr>
</table>

## hc / backup.weekly-days

SSIM 0.6176

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.weekly-days.webp" width="480" alt="mock hc backup.weekly-days"></td>
<td><img src="app-captures/hc/backup.weekly-days.webp" width="480" alt="app hc backup.weekly-days"></td>
</tr>
</table>

## hc / tds.tcs-role

SSIM 0.6177

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.tcs-role.webp" width="480" alt="mock hc tds.tcs-role"></td>
<td><img src="app-captures/hc/tds.tcs-role.webp" width="480" alt="app hc tds.tcs-role"></td>
</tr>
</table>

## dark / einvoice.exported

SSIM 0.6179

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/einvoice.exported.webp" width="480" alt="mock dark einvoice.exported"></td>
<td><img src="app-captures/dark/einvoice.exported.webp" width="480" alt="app dark einvoice.exported"></td>
</tr>
</table>

## light / gst-registrations.counted

SSIM 0.6180

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst-registrations.counted.webp" width="480" alt="mock light gst-registrations.counted"></td>
<td><img src="app-captures/light/gst-registrations.counted.webp" width="480" alt="app light gst-registrations.counted"></td>
</tr>
</table>

## light / ai.purchase-bill.ledger-lines

SSIM 0.6183

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.purchase-bill.ledger-lines.webp" width="480" alt="mock light ai.purchase-bill.ledger-lines"></td>
<td><img src="app-captures/light/ai.purchase-bill.ledger-lines.webp" width="480" alt="app light ai.purchase-bill.ledger-lines"></td>
</tr>
</table>

## dark / einvoice.export

SSIM 0.6187

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/einvoice.export.webp" width="480" alt="mock dark einvoice.export"></td>
<td><img src="app-captures/dark/einvoice.export.webp" width="480" alt="app dark einvoice.export"></td>
</tr>
</table>

## dark / import.pulled-again

SSIM 0.6191

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.pulled-again.webp" width="480" alt="mock dark import.pulled-again"></td>
<td><img src="app-captures/dark/import.pulled-again.webp" width="480" alt="app dark import.pulled-again"></td>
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

## light / import.no-company

SSIM 0.6192

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.no-company.webp" width="480" alt="mock light import.no-company"></td>
<td><img src="app-captures/light/import.no-company.webp" width="480" alt="app light import.no-company"></td>
</tr>
</table>

## light / sales-invoice.gstin-chosen

SSIM 0.6200

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.gstin-chosen.webp" width="480" alt="mock light sales-invoice.gstin-chosen"></td>
<td><img src="app-captures/light/sales-invoice.gstin-chosen.webp" width="480" alt="app light sales-invoice.gstin-chosen"></td>
</tr>
</table>

## dark / payroll.salary-edit

SSIM 0.6203

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.salary-edit.webp" width="480" alt="mock dark payroll.salary-edit"></td>
<td><img src="app-captures/dark/payroll.salary-edit.webp" width="480" alt="app dark payroll.salary-edit"></td>
</tr>
</table>

## light / backup.updates-file-matches

SSIM 0.6203

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.updates-file-matches.webp" width="480" alt="mock light backup.updates-file-matches"></td>
<td><img src="app-captures/light/backup.updates-file-matches.webp" width="480" alt="app light backup.updates-file-matches"></td>
</tr>
</table>

## hc / day-book.print-preview

SSIM 0.6206

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/day-book.print-preview.webp" width="480" alt="mock hc day-book.print-preview"></td>
<td><img src="app-captures/hc/day-book.print-preview.webp" width="480" alt="app hc day-book.print-preview"></td>
</tr>
</table>

## hc / sales-invoice.gst-inter-state

SSIM 0.6208

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.gst-inter-state.webp" width="480" alt="mock hc sales-invoice.gst-inter-state"></td>
<td><img src="app-captures/hc/sales-invoice.gst-inter-state.webp" width="480" alt="app hc sales-invoice.gst-inter-state"></td>
</tr>
</table>

## light / ai.ai-settings.local

SSIM 0.6208

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.ai-settings.local.webp" width="480" alt="mock light ai.ai-settings.local"></td>
<td><img src="app-captures/light/ai.ai-settings.local.webp" width="480" alt="app light ai.ai-settings.local"></td>
</tr>
</table>

## hc / sales-invoice.alter

SSIM 0.6212

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.alter.webp" width="480" alt="mock hc sales-invoice.alter"></td>
<td><img src="app-captures/hc/sales-invoice.alter.webp" width="480" alt="app hc sales-invoice.alter"></td>
</tr>
</table>

## hc / einvoice.default

SSIM 0.6214

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/einvoice.default.webp" width="480" alt="mock hc einvoice.default"></td>
<td><img src="app-captures/hc/einvoice.default.webp" width="480" alt="app hc einvoice.default"></td>
</tr>
</table>

## hc / balance-sheet.voucher-audit-loading

SSIM 0.6215

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-audit-loading.webp" width="480" alt="mock hc balance-sheet.voucher-audit-loading"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-audit-loading.webp" width="480" alt="app hc balance-sheet.voucher-audit-loading"></td>
</tr>
</table>

## hc / stock-summary.default

SSIM 0.6219

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-summary.default.webp" width="480" alt="mock hc stock-summary.default"></td>
<td><img src="app-captures/hc/stock-summary.default.webp" width="480" alt="app hc stock-summary.default"></td>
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

## light / sales-invoice.einvoice-not-ready

SSIM 0.6220

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.einvoice-not-ready.webp" width="480" alt="mock light sales-invoice.einvoice-not-ready"></td>
<td><img src="app-captures/light/sales-invoice.einvoice-not-ready.webp" width="480" alt="app light sales-invoice.einvoice-not-ready"></td>
</tr>
</table>

## dark / sales-invoice.save-confirm

SSIM 0.6220

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.save-confirm.webp" width="480" alt="mock dark sales-invoice.save-confirm"></td>
<td><img src="app-captures/dark/sales-invoice.save-confirm.webp" width="480" alt="app dark sales-invoice.save-confirm"></td>
</tr>
</table>

## dark / sales-invoice.print-preview

SSIM 0.6221

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.print-preview.webp" width="480" alt="mock dark sales-invoice.print-preview"></td>
<td><img src="app-captures/dark/sales-invoice.print-preview.webp" width="480" alt="app dark sales-invoice.print-preview"></td>
</tr>
</table>

## light / budget-columns.as-at

SSIM 0.6221

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budget-columns.as-at.webp" width="480" alt="mock light budget-columns.as-at"></td>
<td><img src="app-captures/light/budget-columns.as-at.webp" width="480" alt="app light budget-columns.as-at"></td>
</tr>
</table>

## light / balance-sheet.detailed

SSIM 0.6222

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.detailed.webp" width="480" alt="mock light balance-sheet.detailed"></td>
<td><img src="app-captures/light/balance-sheet.detailed.webp" width="480" alt="app light balance-sheet.detailed"></td>
</tr>
</table>

## dark / sales-invoice.godown-allocation

SSIM 0.6223

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.godown-allocation.webp" width="480" alt="mock dark sales-invoice.godown-allocation"></td>
<td><img src="app-captures/dark/sales-invoice.godown-allocation.webp" width="480" alt="app dark sales-invoice.godown-allocation"></td>
</tr>
</table>

## light / budget-columns.trial-balance

SSIM 0.6223

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budget-columns.trial-balance.webp" width="480" alt="mock light budget-columns.trial-balance"></td>
<td><img src="app-captures/light/budget-columns.trial-balance.webp" width="480" alt="app light budget-columns.trial-balance"></td>
</tr>
</table>

## hc / profit-and-loss.default

SSIM 0.6225

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.default.webp" width="480" alt="mock hc profit-and-loss.default"></td>
<td><img src="app-captures/hc/profit-and-loss.default.webp" width="480" alt="app hc profit-and-loss.default"></td>
</tr>
</table>

## dark / ratio-analysis.default

SSIM 0.6228

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ratio-analysis.default.webp" width="480" alt="mock dark ratio-analysis.default"></td>
<td><img src="app-captures/dark/ratio-analysis.default.webp" width="480" alt="app dark ratio-analysis.default"></td>
</tr>
</table>

## hc / home.auditor

SSIM 0.6230

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.auditor.webp" width="480" alt="mock hc home.auditor"></td>
<td><img src="app-captures/hc/home.auditor.webp" width="480" alt="app hc home.auditor"></td>
</tr>
</table>

## dark / home.nudge-open

SSIM 0.6232

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.nudge-open.webp" width="480" alt="mock dark home.nudge-open"></td>
<td><img src="app-captures/dark/home.nudge-open.webp" width="480" alt="app dark home.nudge-open"></td>
</tr>
</table>

## light / budget-columns.group

SSIM 0.6232

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budget-columns.group.webp" width="480" alt="mock light budget-columns.group"></td>
<td><img src="app-captures/light/budget-columns.group.webp" width="480" alt="app light budget-columns.group"></td>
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

## hc / payroll.income-tax

SSIM 0.6234

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.income-tax.webp" width="480" alt="mock hc payroll.income-tax"></td>
<td><img src="app-captures/hc/payroll.income-tax.webp" width="480" alt="app hc payroll.income-tax"></td>
</tr>
</table>

## light / sales-invoice.gstin-choose

SSIM 0.6236

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.gstin-choose.webp" width="480" alt="mock light sales-invoice.gstin-choose"></td>
<td><img src="app-captures/light/sales-invoice.gstin-choose.webp" width="480" alt="app light sales-invoice.gstin-choose"></td>
</tr>
</table>

## hc / ca.sheet-stock-items

SSIM 0.6239

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ca.sheet-stock-items.webp" width="480" alt="mock hc ca.sheet-stock-items"></td>
<td><img src="app-captures/hc/ca.sheet-stock-items.webp" width="480" alt="app hc ca.sheet-stock-items"></td>
</tr>
</table>

## hc / ca.export

SSIM 0.6244

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ca.export.webp" width="480" alt="mock hc ca.export"></td>
<td><img src="app-captures/hc/ca.export.webp" width="480" alt="app hc ca.export"></td>
</tr>
</table>

## light / ai.ai-settings.local-download-failed

SSIM 0.6244

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.ai-settings.local-download-failed.webp" width="480" alt="mock light ai.ai-settings.local-download-failed"></td>
<td><img src="app-captures/light/ai.ai-settings.local-download-failed.webp" width="480" alt="app light ai.ai-settings.local-download-failed"></td>
</tr>
</table>

## hc / bank.brs

SSIM 0.6245

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank.brs.webp" width="480" alt="mock hc bank.brs"></td>
<td><img src="app-captures/hc/bank.brs.webp" width="480" alt="app hc bank.brs"></td>
</tr>
</table>

## hc / backup.monthly-dates

SSIM 0.6248

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.monthly-dates.webp" width="480" alt="mock hc backup.monthly-dates"></td>
<td><img src="app-captures/hc/backup.monthly-dates.webp" width="480" alt="app hc backup.monthly-dates"></td>
</tr>
</table>

## dark / sales-invoice.batch-allocation

SSIM 0.6250

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.batch-allocation.webp" width="480" alt="mock dark sales-invoice.batch-allocation"></td>
<td><img src="app-captures/dark/sales-invoice.batch-allocation.webp" width="480" alt="app dark sales-invoice.batch-allocation"></td>
</tr>
</table>

## dark / bank.create-voucher

SSIM 0.6251

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bank.create-voucher.webp" width="480" alt="mock dark bank.create-voucher"></td>
<td><img src="app-captures/dark/bank.create-voucher.webp" width="480" alt="app dark bank.create-voucher"></td>
</tr>
</table>

## hc / stock-summary.loading

SSIM 0.6251

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-summary.loading.webp" width="480" alt="mock hc stock-summary.loading"></td>
<td><img src="app-captures/hc/stock-summary.loading.webp" width="480" alt="app hc stock-summary.loading"></td>
</tr>
</table>

## light / sales-invoice.tracking

SSIM 0.6252

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.tracking.webp" width="480" alt="mock light sales-invoice.tracking"></td>
<td><img src="app-captures/light/sales-invoice.tracking.webp" width="480" alt="app light sales-invoice.tracking"></td>
</tr>
</table>

## hc / sales-invoice.print-preview

SSIM 0.6252

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.print-preview.webp" width="480" alt="mock hc sales-invoice.print-preview"></td>
<td><img src="app-captures/hc/sales-invoice.print-preview.webp" width="480" alt="app hc sales-invoice.print-preview"></td>
</tr>
</table>

## hc / sales-invoice.multi-user

SSIM 0.6253

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.multi-user.webp" width="480" alt="mock hc sales-invoice.multi-user"></td>
<td><img src="app-captures/hc/sales-invoice.multi-user.webp" width="480" alt="app hc sales-invoice.multi-user"></td>
</tr>
</table>

## light / sales-invoice.godown-allocation

SSIM 0.6254

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.godown-allocation.webp" width="480" alt="mock light sales-invoice.godown-allocation"></td>
<td><img src="app-captures/light/sales-invoice.godown-allocation.webp" width="480" alt="app light sales-invoice.godown-allocation"></td>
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

## dark / tds.statement-27q

SSIM 0.6255

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.statement-27q.webp" width="480" alt="mock dark tds.statement-27q"></td>
<td><img src="app-captures/dark/tds.statement-27q.webp" width="480" alt="app dark tds.statement-27q"></td>
</tr>
</table>

## light / profit-and-loss.provisional

SSIM 0.6258

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.provisional.webp" width="480" alt="mock light profit-and-loss.provisional"></td>
<td><img src="app-captures/light/profit-and-loss.provisional.webp" width="480" alt="app light profit-and-loss.provisional"></td>
</tr>
</table>

## light / sales-invoice.manual-override

SSIM 0.6259

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.manual-override.webp" width="480" alt="mock light sales-invoice.manual-override"></td>
<td><img src="app-captures/light/sales-invoice.manual-override.webp" width="480" alt="app light sales-invoice.manual-override"></td>
</tr>
</table>

## light / trial-balance.auto-column

SSIM 0.6259

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/trial-balance.auto-column.webp" width="480" alt="mock light trial-balance.auto-column"></td>
<td><img src="app-captures/light/trial-balance.auto-column.webp" width="480" alt="app light trial-balance.auto-column"></td>
</tr>
</table>

## hc / gst.recon-explain

SSIM 0.6266

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.recon-explain.webp" width="480" alt="mock hc gst.recon-explain"></td>
<td><img src="app-captures/hc/gst.recon-explain.webp" width="480" alt="app hc gst.recon-explain"></td>
</tr>
</table>

## hc / hi.sales-invoice.default

SSIM 0.6268

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.sales-invoice.default.webp" width="480" alt="mock hc hi.sales-invoice.default"></td>
<td><img src="app-captures/hc/hi.sales-invoice.default.webp" width="480" alt="app hc hi.sales-invoice.default"></td>
</tr>
</table>

## hc / sales-invoice.default

SSIM 0.6268

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.default.webp" width="480" alt="mock hc sales-invoice.default"></td>
<td><img src="app-captures/hc/sales-invoice.default.webp" width="480" alt="app hc sales-invoice.default"></td>
</tr>
</table>

## dark / party-docs.wording

SSIM 0.6268

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/party-docs.wording.webp" width="480" alt="mock dark party-docs.wording"></td>
<td><img src="app-captures/dark/party-docs.wording.webp" width="480" alt="app dark party-docs.wording"></td>
</tr>
</table>

## hc / payroll.pay-head-pt

SSIM 0.6271

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.pay-head-pt.webp" width="480" alt="mock hc payroll.pay-head-pt"></td>
<td><img src="app-captures/hc/payroll.pay-head-pt.webp" width="480" alt="app hc payroll.pay-head-pt"></td>
</tr>
</table>

## light / backup.restore

SSIM 0.6271

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.restore.webp" width="480" alt="mock light backup.restore"></td>
<td><img src="app-captures/light/backup.restore.webp" width="480" alt="app light backup.restore"></td>
</tr>
</table>

## light / sales-invoice.batch-allocation

SSIM 0.6272

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.batch-allocation.webp" width="480" alt="mock light sales-invoice.batch-allocation"></td>
<td><img src="app-captures/light/sales-invoice.batch-allocation.webp" width="480" alt="app light sales-invoice.batch-allocation"></td>
</tr>
</table>

## light / sales-invoice.cost-centres

SSIM 0.6274

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.cost-centres.webp" width="480" alt="mock light sales-invoice.cost-centres"></td>
<td><img src="app-captures/light/sales-invoice.cost-centres.webp" width="480" alt="app light sales-invoice.cost-centres"></td>
</tr>
</table>

## light / sales-invoice.as-voucher

SSIM 0.6275

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.as-voucher.webp" width="480" alt="mock light sales-invoice.as-voucher"></td>
<td><img src="app-captures/light/sales-invoice.as-voucher.webp" width="480" alt="app light sales-invoice.as-voucher"></td>
</tr>
</table>

## hc / hi.home.default

SSIM 0.6275

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.home.default.webp" width="480" alt="mock hc hi.home.default"></td>
<td><img src="app-captures/hc/hi.home.default.webp" width="480" alt="app hc hi.home.default"></td>
</tr>
</table>

## light / payroll.salary-challan

SSIM 0.6278

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.salary-challan.webp" width="480" alt="mock light payroll.salary-challan"></td>
<td><img src="app-captures/light/payroll.salary-challan.webp" width="480" alt="app light payroll.salary-challan"></td>
</tr>
</table>

## light / sales-invoice.period-locked

SSIM 0.6279

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.period-locked.webp" width="480" alt="mock light sales-invoice.period-locked"></td>
<td><img src="app-captures/light/sales-invoice.period-locked.webp" width="480" alt="app light sales-invoice.period-locked"></td>
</tr>
</table>

## light / bank.rule-voucher

SSIM 0.6279

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank.rule-voucher.webp" width="480" alt="mock light bank.rule-voucher"></td>
<td><img src="app-captures/light/bank.rule-voucher.webp" width="480" alt="app light bank.rule-voucher"></td>
</tr>
</table>

## light / tds.statement-27q

SSIM 0.6280

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.statement-27q.webp" width="480" alt="mock light tds.statement-27q"></td>
<td><img src="app-captures/light/tds.statement-27q.webp" width="480" alt="app light tds.statement-27q"></td>
</tr>
</table>

## hc / outstanding.loading

SSIM 0.6282

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/outstanding.loading.webp" width="480" alt="mock hc outstanding.loading"></td>
<td><img src="app-captures/hc/outstanding.loading.webp" width="480" alt="app hc outstanding.loading"></td>
</tr>
</table>

## dark / gst-registrations.counted

SSIM 0.6292

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst-registrations.counted.webp" width="480" alt="mock dark gst-registrations.counted"></td>
<td><img src="app-captures/dark/gst-registrations.counted.webp" width="480" alt="app dark gst-registrations.counted"></td>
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

## dark / sales-invoice.cost-centres

SSIM 0.6297

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.cost-centres.webp" width="480" alt="mock dark sales-invoice.cost-centres"></td>
<td><img src="app-captures/dark/sales-invoice.cost-centres.webp" width="480" alt="app dark sales-invoice.cost-centres"></td>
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

## hc / balance-sheet.ledger-monthly-auto-column

SSIM 0.6298

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.ledger-monthly-auto-column.webp" width="480" alt="mock hc balance-sheet.ledger-monthly-auto-column"></td>
<td><img src="app-captures/hc/balance-sheet.ledger-monthly-auto-column.webp" width="480" alt="app hc balance-sheet.ledger-monthly-auto-column"></td>
</tr>
</table>

## light / backup.updates-file-differs

SSIM 0.6300

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.updates-file-differs.webp" width="480" alt="mock light backup.updates-file-differs"></td>
<td><img src="app-captures/light/backup.updates-file-differs.webp" width="480" alt="app light backup.updates-file-differs"></td>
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

## light / ai.ai-settings.cloud

SSIM 0.6311

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.ai-settings.cloud.webp" width="480" alt="mock light ai.ai-settings.cloud"></td>
<td><img src="app-captures/light/ai.ai-settings.cloud.webp" width="480" alt="app light ai.ai-settings.cloud"></td>
</tr>
</table>

## hc / hi.sales-invoice.print-preview

SSIM 0.6311

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.sales-invoice.print-preview.webp" width="480" alt="mock hc hi.sales-invoice.print-preview"></td>
<td><img src="app-captures/hc/hi.sales-invoice.print-preview.webp" width="480" alt="app hc hi.sales-invoice.print-preview"></td>
</tr>
</table>

## light / sales-invoice.against-order

SSIM 0.6313

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.against-order.webp" width="480" alt="mock light sales-invoice.against-order"></td>
<td><img src="app-captures/light/sales-invoice.against-order.webp" width="480" alt="app light sales-invoice.against-order"></td>
</tr>
</table>

## dark / hi.sales-invoice.print-preview

SSIM 0.6314

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.sales-invoice.print-preview.webp" width="480" alt="mock dark hi.sales-invoice.print-preview"></td>
<td><img src="app-captures/dark/hi.sales-invoice.print-preview.webp" width="480" alt="app dark hi.sales-invoice.print-preview"></td>
</tr>
</table>

## light / backup.upgraded

SSIM 0.6315

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.upgraded.webp" width="480" alt="mock light backup.upgraded"></td>
<td><img src="app-captures/light/backup.upgraded.webp" width="480" alt="app light backup.upgraded"></td>
</tr>
</table>

## hc / payment.overdraft

SSIM 0.6315

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payment.overdraft.webp" width="480" alt="mock hc payment.overdraft"></td>
<td><img src="app-captures/hc/payment.overdraft.webp" width="480" alt="app hc payment.overdraft"></td>
</tr>
</table>

## dark / payroll.salary-challan

SSIM 0.6317

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.salary-challan.webp" width="480" alt="mock dark payroll.salary-challan"></td>
<td><img src="app-captures/dark/payroll.salary-challan.webp" width="480" alt="app dark payroll.salary-challan"></td>
</tr>
</table>

## light / hi.import.file-missing-choice

SSIM 0.6318

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.import.file-missing-choice.webp" width="480" alt="mock light hi.import.file-missing-choice"></td>
<td><img src="app-captures/light/hi.import.file-missing-choice.webp" width="480" alt="app light hi.import.file-missing-choice"></td>
</tr>
</table>

## light / party-docs.wording

SSIM 0.6318

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/party-docs.wording.webp" width="480" alt="mock light party-docs.wording"></td>
<td><img src="app-captures/light/party-docs.wording.webp" width="480" alt="app light party-docs.wording"></td>
</tr>
</table>

## hc / party-docs.statement

SSIM 0.6322

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/party-docs.statement.webp" width="480" alt="mock hc party-docs.statement"></td>
<td><img src="app-captures/hc/party-docs.statement.webp" width="480" alt="app hc party-docs.statement"></td>
</tr>
</table>

## light / ai.quick-entry.rejected

SSIM 0.6325

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.quick-entry.rejected.webp" width="480" alt="mock light ai.quick-entry.rejected"></td>
<td><img src="app-captures/light/ai.quick-entry.rejected.webp" width="480" alt="app light ai.quick-entry.rejected"></td>
</tr>
</table>

## hc / payroll.pay-head-attendance

SSIM 0.6327

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.pay-head-attendance.webp" width="480" alt="mock hc payroll.pay-head-attendance"></td>
<td><img src="app-captures/hc/payroll.pay-head-attendance.webp" width="480" alt="app hc payroll.pay-head-attendance"></td>
</tr>
</table>

## light / backup.restore-refused

SSIM 0.6329

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.restore-refused.webp" width="480" alt="mock light backup.restore-refused"></td>
<td><img src="app-captures/light/backup.restore-refused.webp" width="480" alt="app light backup.restore-refused"></td>
</tr>
</table>

## light / ai.quick-entry.proposal

SSIM 0.6329

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.quick-entry.proposal.webp" width="480" alt="mock light ai.quick-entry.proposal"></td>
<td><img src="app-captures/light/ai.quick-entry.proposal.webp" width="480" alt="app light ai.quick-entry.proposal"></td>
</tr>
</table>

## hc / outstanding.payables

SSIM 0.6331

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/outstanding.payables.webp" width="480" alt="mock hc outstanding.payables"></td>
<td><img src="app-captures/hc/outstanding.payables.webp" width="480" alt="app hc outstanding.payables"></td>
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

## hc / stock-journal.alter-mfg-additional

SSIM 0.6335

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.alter-mfg-additional.webp" width="480" alt="mock hc stock-journal.alter-mfg-additional"></td>
<td><img src="app-captures/hc/stock-journal.alter-mfg-additional.webp" width="480" alt="app hc stock-journal.alter-mfg-additional"></td>
</tr>
</table>

## dark / import.default

SSIM 0.6341

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.default.webp" width="480" alt="mock dark import.default"></td>
<td><img src="app-captures/dark/import.default.webp" width="480" alt="app dark import.default"></td>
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

## light / import.default

SSIM 0.6344

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.default.webp" width="480" alt="mock light import.default"></td>
<td><img src="app-captures/light/import.default.webp" width="480" alt="app light import.default"></td>
</tr>
</table>

## light / sales-invoice.item-list

SSIM 0.6345

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.item-list.webp" width="480" alt="mock light sales-invoice.item-list"></td>
<td><img src="app-captures/light/sales-invoice.item-list.webp" width="480" alt="app light sales-invoice.item-list"></td>
</tr>
</table>

## dark / profit-and-loss.provisional

SSIM 0.6346

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.provisional.webp" width="480" alt="mock dark profit-and-loss.provisional"></td>
<td><img src="app-captures/dark/profit-and-loss.provisional.webp" width="480" alt="app dark profit-and-loss.provisional"></td>
</tr>
</table>

## dark / import.imported

SSIM 0.6346

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.imported.webp" width="480" alt="mock dark import.imported"></td>
<td><img src="app-captures/dark/import.imported.webp" width="480" alt="app dark import.imported"></td>
</tr>
</table>

## hc / receipt.default

SSIM 0.6348

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/receipt.default.webp" width="480" alt="mock hc receipt.default"></td>
<td><img src="app-captures/hc/receipt.default.webp" width="480" alt="app hc receipt.default"></td>
</tr>
</table>

## light / sales-invoice.validation-error

SSIM 0.6351

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.validation-error.webp" width="480" alt="mock light sales-invoice.validation-error"></td>
<td><img src="app-captures/light/sales-invoice.validation-error.webp" width="480" alt="app light sales-invoice.validation-error"></td>
</tr>
</table>

## light / review.default

SSIM 0.6351

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/review.default.webp" width="480" alt="mock light review.default"></td>
<td><img src="app-captures/light/review.default.webp" width="480" alt="app light review.default"></td>
</tr>
</table>

## dark / sales-invoice.tracking

SSIM 0.6351

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.tracking.webp" width="480" alt="mock dark sales-invoice.tracking"></td>
<td><img src="app-captures/dark/sales-invoice.tracking.webp" width="480" alt="app dark sales-invoice.tracking"></td>
</tr>
</table>

## hc / payment.bill-wise

SSIM 0.6353

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payment.bill-wise.webp" width="480" alt="mock hc payment.bill-wise"></td>
<td><img src="app-captures/hc/payment.bill-wise.webp" width="480" alt="app hc payment.bill-wise"></td>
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

## hc / balance-sheet.ledger-monthly

SSIM 0.6361

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.ledger-monthly.webp" width="480" alt="mock hc balance-sheet.ledger-monthly"></td>
<td><img src="app-captures/hc/balance-sheet.ledger-monthly.webp" width="480" alt="app hc balance-sheet.ledger-monthly"></td>
</tr>
</table>

## dark / review.default

SSIM 0.6364

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/review.default.webp" width="480" alt="mock dark review.default"></td>
<td><img src="app-captures/dark/review.default.webp" width="480" alt="app dark review.default"></td>
</tr>
</table>

## light / day-book.type-list

SSIM 0.6365

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/day-book.type-list.webp" width="480" alt="mock light day-book.type-list"></td>
<td><img src="app-captures/light/day-book.type-list.webp" width="480" alt="app light day-book.type-list"></td>
</tr>
</table>

## light / sales-invoice.multi-user

SSIM 0.6366

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.multi-user.webp" width="480" alt="mock light sales-invoice.multi-user"></td>
<td><img src="app-captures/light/sales-invoice.multi-user.webp" width="480" alt="app light sales-invoice.multi-user"></td>
</tr>
</table>

## light / balance-sheet.ledger-daily

SSIM 0.6368

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.ledger-daily.webp" width="480" alt="mock light balance-sheet.ledger-daily"></td>
<td><img src="app-captures/light/balance-sheet.ledger-daily.webp" width="480" alt="app light balance-sheet.ledger-daily"></td>
</tr>
</table>

## light / balance-sheet.ledger-daily-highlow

SSIM 0.6368

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.ledger-daily-highlow.webp" width="480" alt="mock light balance-sheet.ledger-daily-highlow"></td>
<td><img src="app-captures/light/balance-sheet.ledger-daily-highlow.webp" width="480" alt="app light balance-sheet.ledger-daily-highlow"></td>
</tr>
</table>

## dark / masters.ledgers

SSIM 0.6370

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.ledgers.webp" width="480" alt="mock dark masters.ledgers"></td>
<td><img src="app-captures/dark/masters.ledgers.webp" width="480" alt="app dark masters.ledgers"></td>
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

## hc / ca.sheet-delete-template

SSIM 0.6374

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ca.sheet-delete-template.webp" width="480" alt="mock hc ca.sheet-delete-template"></td>
<td><img src="app-captures/hc/ca.sheet-delete-template.webp" width="480" alt="app hc ca.sheet-delete-template"></td>
</tr>
</table>

## light / balance-sheet.voucher-irn-recorded

SSIM 0.6377

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-irn-recorded.webp" width="480" alt="mock light balance-sheet.voucher-irn-recorded"></td>
<td><img src="app-captures/light/balance-sheet.voucher-irn-recorded.webp" width="480" alt="app light balance-sheet.voucher-irn-recorded"></td>
</tr>
</table>

## hc / company.details

SSIM 0.6378

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/company.details.webp" width="480" alt="mock hc company.details"></td>
<td><img src="app-captures/hc/company.details.webp" width="480" alt="app hc company.details"></td>
</tr>
</table>

## light / sales-invoice.default

SSIM 0.6380

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.default.webp" width="480" alt="mock light sales-invoice.default"></td>
<td><img src="app-captures/light/sales-invoice.default.webp" width="480" alt="app light sales-invoice.default"></td>
</tr>
</table>

## dark / payroll.form138-written

SSIM 0.6382

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.form138-written.webp" width="480" alt="mock dark payroll.form138-written"></td>
<td><img src="app-captures/dark/payroll.form138-written.webp" width="480" alt="app dark payroll.form138-written"></td>
</tr>
</table>

## light / hi.sales-invoice.default

SSIM 0.6390

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.sales-invoice.default.webp" width="480" alt="mock light hi.sales-invoice.default"></td>
<td><img src="app-captures/light/hi.sales-invoice.default.webp" width="480" alt="app light hi.sales-invoice.default"></td>
</tr>
</table>

## dark / sales-invoice.against-order

SSIM 0.6391

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.against-order.webp" width="480" alt="mock dark sales-invoice.against-order"></td>
<td><img src="app-captures/dark/sales-invoice.against-order.webp" width="480" alt="app dark sales-invoice.against-order"></td>
</tr>
</table>

## light / import.imported

SSIM 0.6392

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.imported.webp" width="480" alt="mock light import.imported"></td>
<td><img src="app-captures/light/import.imported.webp" width="480" alt="app light import.imported"></td>
</tr>
</table>

## hc / company.changed

SSIM 0.6392

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/company.changed.webp" width="480" alt="mock hc company.changed"></td>
<td><img src="app-captures/hc/company.changed.webp" width="480" alt="app hc company.changed"></td>
</tr>
</table>

## hc / payment.gstin-choose

SSIM 0.6393

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payment.gstin-choose.webp" width="480" alt="mock hc payment.gstin-choose"></td>
<td><img src="app-captures/hc/payment.gstin-choose.webp" width="480" alt="app hc payment.gstin-choose"></td>
</tr>
</table>

## hc / stock-journal.alter

SSIM 0.6394

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.alter.webp" width="480" alt="mock hc stock-journal.alter"></td>
<td><img src="app-captures/hc/stock-journal.alter.webp" width="480" alt="app hc stock-journal.alter"></td>
</tr>
</table>

## dark / import.check-failed

SSIM 0.6395

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.check-failed.webp" width="480" alt="mock dark import.check-failed"></td>
<td><img src="app-captures/dark/import.check-failed.webp" width="480" alt="app dark import.check-failed"></td>
</tr>
</table>

## light / profit-and-loss.print-busy

SSIM 0.6396

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.print-busy.webp" width="480" alt="mock light profit-and-loss.print-busy"></td>
<td><img src="app-captures/light/profit-and-loss.print-busy.webp" width="480" alt="app light profit-and-loss.print-busy"></td>
</tr>
</table>

## dark / sales-invoice.gstin-chosen

SSIM 0.6396

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.gstin-chosen.webp" width="480" alt="mock dark sales-invoice.gstin-chosen"></td>
<td><img src="app-captures/dark/sales-invoice.gstin-chosen.webp" width="480" alt="app dark sales-invoice.gstin-chosen"></td>
</tr>
</table>

## dark / budget-columns.group

SSIM 0.6396

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budget-columns.group.webp" width="480" alt="mock dark budget-columns.group"></td>
<td><img src="app-captures/dark/budget-columns.group.webp" width="480" alt="app dark budget-columns.group"></td>
</tr>
</table>

## dark / sales-invoice.einvoice-not-ready

SSIM 0.6396

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.einvoice-not-ready.webp" width="480" alt="mock dark sales-invoice.einvoice-not-ready"></td>
<td><img src="app-captures/dark/sales-invoice.einvoice-not-ready.webp" width="480" alt="app dark sales-invoice.einvoice-not-ready"></td>
</tr>
</table>

## light / profit-and-loss.print-range-error

SSIM 0.6396

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.print-range-error.webp" width="480" alt="mock light profit-and-loss.print-range-error"></td>
<td><img src="app-captures/light/profit-and-loss.print-range-error.webp" width="480" alt="app light profit-and-loss.print-range-error"></td>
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

## dark / sales-invoice.item-list

SSIM 0.6400

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.item-list.webp" width="480" alt="mock dark sales-invoice.item-list"></td>
<td><img src="app-captures/dark/sales-invoice.item-list.webp" width="480" alt="app dark sales-invoice.item-list"></td>
</tr>
</table>

## dark / sales-invoice.as-voucher

SSIM 0.6401

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.as-voucher.webp" width="480" alt="mock dark sales-invoice.as-voucher"></td>
<td><img src="app-captures/dark/sales-invoice.as-voucher.webp" width="480" alt="app dark sales-invoice.as-voucher"></td>
</tr>
</table>

## light / backup.restored

SSIM 0.6404

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.restored.webp" width="480" alt="mock light backup.restored"></td>
<td><img src="app-captures/light/backup.restored.webp" width="480" alt="app light backup.restored"></td>
</tr>
</table>

## light / sales-invoice.alter-cash

SSIM 0.6406

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.alter-cash.webp" width="480" alt="mock light sales-invoice.alter-cash"></td>
<td><img src="app-captures/light/sales-invoice.alter-cash.webp" width="480" alt="app light sales-invoice.alter-cash"></td>
</tr>
</table>

## light / import.check-failed

SSIM 0.6406

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.check-failed.webp" width="480" alt="mock light import.check-failed"></td>
<td><img src="app-captures/light/import.check-failed.webp" width="480" alt="app light import.check-failed"></td>
</tr>
</table>

## dark / budget-columns.as-at

SSIM 0.6409

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budget-columns.as-at.webp" width="480" alt="mock dark budget-columns.as-at"></td>
<td><img src="app-captures/dark/budget-columns.as-at.webp" width="480" alt="app dark budget-columns.as-at"></td>
</tr>
</table>

## dark / budget-columns.trial-balance

SSIM 0.6411

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budget-columns.trial-balance.webp" width="480" alt="mock dark budget-columns.trial-balance"></td>
<td><img src="app-captures/dark/budget-columns.trial-balance.webp" width="480" alt="app dark budget-columns.trial-balance"></td>
</tr>
</table>

## light / balance-sheet.voucher-irn-mismatch

SSIM 0.6414

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-irn-mismatch.webp" width="480" alt="mock light balance-sheet.voucher-irn-mismatch"></td>
<td><img src="app-captures/light/balance-sheet.voucher-irn-mismatch.webp" width="480" alt="app light balance-sheet.voucher-irn-mismatch"></td>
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

## hc / home.adjust-rule

SSIM 0.6423

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.adjust-rule.webp" width="480" alt="mock hc home.adjust-rule"></td>
<td><img src="app-captures/hc/home.adjust-rule.webp" width="480" alt="app hc home.adjust-rule"></td>
</tr>
</table>

## light / sales-invoice.gst-inter-state

SSIM 0.6424

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.gst-inter-state.webp" width="480" alt="mock light sales-invoice.gst-inter-state"></td>
<td><img src="app-captures/light/sales-invoice.gst-inter-state.webp" width="480" alt="app light sales-invoice.gst-inter-state"></td>
</tr>
</table>

## hc / stock-journal.alter-mfg

SSIM 0.6424

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.alter-mfg.webp" width="480" alt="mock hc stock-journal.alter-mfg"></td>
<td><img src="app-captures/hc/stock-journal.alter-mfg.webp" width="480" alt="app hc stock-journal.alter-mfg"></td>
</tr>
</table>

## light / payroll.form138-written

SSIM 0.6429

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.form138-written.webp" width="480" alt="mock light payroll.form138-written"></td>
<td><img src="app-captures/light/payroll.form138-written.webp" width="480" alt="app light payroll.form138-written"></td>
</tr>
</table>

## light / tds.tcs-details

SSIM 0.6431

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.tcs-details.webp" width="480" alt="mock light tds.tcs-details"></td>
<td><img src="app-captures/light/tds.tcs-details.webp" width="480" alt="app light tds.tcs-details"></td>
</tr>
</table>

## dark / hi.import.file-missing-choice

SSIM 0.6431

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.import.file-missing-choice.webp" width="480" alt="mock dark hi.import.file-missing-choice"></td>
<td><img src="app-captures/dark/hi.import.file-missing-choice.webp" width="480" alt="app dark hi.import.file-missing-choice"></td>
</tr>
</table>

## hc / credit-note.validation-error

SSIM 0.6433

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/credit-note.validation-error.webp" width="480" alt="mock hc credit-note.validation-error"></td>
<td><img src="app-captures/hc/credit-note.validation-error.webp" width="480" alt="app hc credit-note.validation-error"></td>
</tr>
</table>

## light / profit-and-loss.print-config

SSIM 0.6441

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.print-config.webp" width="480" alt="mock light profit-and-loss.print-config"></td>
<td><img src="app-captures/light/profit-and-loss.print-config.webp" width="480" alt="app light profit-and-loss.print-config"></td>
</tr>
</table>

## dark / sales-invoice.gstin-choose

SSIM 0.6442

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.gstin-choose.webp" width="480" alt="mock dark sales-invoice.gstin-choose"></td>
<td><img src="app-captures/dark/sales-invoice.gstin-choose.webp" width="480" alt="app dark sales-invoice.gstin-choose"></td>
</tr>
</table>

## light / home.host-lost

SSIM 0.6447

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.host-lost.webp" width="480" alt="mock light home.host-lost"></td>
<td><img src="app-captures/light/home.host-lost.webp" width="480" alt="app light home.host-lost"></td>
</tr>
</table>

## dark / sales-invoice.validation-error

SSIM 0.6449

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.validation-error.webp" width="480" alt="mock dark sales-invoice.validation-error"></td>
<td><img src="app-captures/dark/sales-invoice.validation-error.webp" width="480" alt="app dark sales-invoice.validation-error"></td>
</tr>
</table>

## light / backup.restore-encrypted

SSIM 0.6450

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.restore-encrypted.webp" width="480" alt="mock light backup.restore-encrypted"></td>
<td><img src="app-captures/light/backup.restore-encrypted.webp" width="480" alt="app light backup.restore-encrypted"></td>
</tr>
</table>

## hc / debit-note.validation-error

SSIM 0.6451

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/debit-note.validation-error.webp" width="480" alt="mock hc debit-note.validation-error"></td>
<td><img src="app-captures/hc/debit-note.validation-error.webp" width="480" alt="app hc debit-note.validation-error"></td>
</tr>
</table>

## dark / day-book.type-list

SSIM 0.6454

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/day-book.type-list.webp" width="480" alt="mock dark day-book.type-list"></td>
<td><img src="app-captures/dark/day-book.type-list.webp" width="480" alt="app dark day-book.type-list"></td>
</tr>
</table>

## dark / home.host-lost

SSIM 0.6454

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.host-lost.webp" width="480" alt="mock dark home.host-lost"></td>
<td><img src="app-captures/dark/home.host-lost.webp" width="480" alt="app dark home.host-lost"></td>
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

## dark / payroll.income-tax

SSIM 0.6456

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.income-tax.webp" width="480" alt="mock dark payroll.income-tax"></td>
<td><img src="app-captures/dark/payroll.income-tax.webp" width="480" alt="app dark payroll.income-tax"></td>
</tr>
</table>

## hc / sales-invoice.export

SSIM 0.6458

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.export.webp" width="480" alt="mock hc sales-invoice.export"></td>
<td><img src="app-captures/hc/sales-invoice.export.webp" width="480" alt="app hc sales-invoice.export"></td>
</tr>
</table>

## dark / hi.masters.ledgers

SSIM 0.6459

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.masters.ledgers.webp" width="480" alt="mock dark hi.masters.ledgers"></td>
<td><img src="app-captures/dark/hi.masters.ledgers.webp" width="480" alt="app dark hi.masters.ledgers"></td>
</tr>
</table>

## hc / stock-journal.validation-error

SSIM 0.6459

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.validation-error.webp" width="480" alt="mock hc stock-journal.validation-error"></td>
<td><img src="app-captures/hc/stock-journal.validation-error.webp" width="480" alt="app hc stock-journal.validation-error"></td>
</tr>
</table>

## hc / tds.details

SSIM 0.6460

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.details.webp" width="480" alt="mock hc tds.details"></td>
<td><img src="app-captures/hc/tds.details.webp" width="480" alt="app hc tds.details"></td>
</tr>
</table>

## hc / balance-sheet.group-monthly

SSIM 0.6461

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.group-monthly.webp" width="480" alt="mock hc balance-sheet.group-monthly"></td>
<td><img src="app-captures/hc/balance-sheet.group-monthly.webp" width="480" alt="app hc balance-sheet.group-monthly"></td>
</tr>
</table>

## dark / sales-invoice.manual-override

SSIM 0.6462

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.manual-override.webp" width="480" alt="mock dark sales-invoice.manual-override"></td>
<td><img src="app-captures/dark/sales-invoice.manual-override.webp" width="480" alt="app dark sales-invoice.manual-override"></td>
</tr>
</table>

## light / profit-and-loss.print-preview

SSIM 0.6463

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.print-preview.webp" width="480" alt="mock light profit-and-loss.print-preview"></td>
<td><img src="app-captures/light/profit-and-loss.print-preview.webp" width="480" alt="app light profit-and-loss.print-preview"></td>
</tr>
</table>

## hc / masters.item-standard-price

SSIM 0.6464

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.item-standard-price.webp" width="480" alt="mock hc masters.item-standard-price"></td>
<td><img src="app-captures/hc/masters.item-standard-price.webp" width="480" alt="app hc masters.item-standard-price"></td>
</tr>
</table>

## dark / balance-sheet.ledger-daily

SSIM 0.6465

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-daily.webp" width="480" alt="mock dark balance-sheet.ledger-daily"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-daily.webp" width="480" alt="app dark balance-sheet.ledger-daily"></td>
</tr>
</table>

## dark / balance-sheet.ledger-daily-highlow

SSIM 0.6465

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-daily-highlow.webp" width="480" alt="mock dark balance-sheet.ledger-daily-highlow"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-daily-highlow.webp" width="480" alt="app dark balance-sheet.ledger-daily-highlow"></td>
</tr>
</table>

## light / balance-sheet.ledger-daily-configure

SSIM 0.6469

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.ledger-daily-configure.webp" width="480" alt="mock light balance-sheet.ledger-daily-configure"></td>
<td><img src="app-captures/light/balance-sheet.ledger-daily-configure.webp" width="480" alt="app light balance-sheet.ledger-daily-configure"></td>
</tr>
</table>

## light / sales-invoice.cost-category-pick

SSIM 0.6470

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.cost-category-pick.webp" width="480" alt="mock light sales-invoice.cost-category-pick"></td>
<td><img src="app-captures/light/sales-invoice.cost-category-pick.webp" width="480" alt="app light sales-invoice.cost-category-pick"></td>
</tr>
</table>

## dark / sales-invoice.period-locked

SSIM 0.6471

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.period-locked.webp" width="480" alt="mock dark sales-invoice.period-locked"></td>
<td><img src="app-captures/dark/sales-invoice.period-locked.webp" width="480" alt="app dark sales-invoice.period-locked"></td>
</tr>
</table>

## light / sales-invoice.mode-list

SSIM 0.6471

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.mode-list.webp" width="480" alt="mock light sales-invoice.mode-list"></td>
<td><img src="app-captures/light/sales-invoice.mode-list.webp" width="480" alt="app light sales-invoice.mode-list"></td>
</tr>
</table>

## hc / tds.loading

SSIM 0.6474

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.loading.webp" width="480" alt="mock hc tds.loading"></td>
<td><img src="app-captures/hc/tds.loading.webp" width="480" alt="app hc tds.loading"></td>
</tr>
</table>

## light / trial-balance.default

SSIM 0.6475

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/trial-balance.default.webp" width="480" alt="mock light trial-balance.default"></td>
<td><img src="app-captures/light/trial-balance.default.webp" width="480" alt="app light trial-balance.default"></td>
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

## hc / journal.alter-tds

SSIM 0.6484

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.alter-tds.webp" width="480" alt="mock hc journal.alter-tds"></td>
<td><img src="app-captures/hc/journal.alter-tds.webp" width="480" alt="app hc journal.alter-tds"></td>
</tr>
</table>

## light / payroll.income-tax

SSIM 0.6486

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.income-tax.webp" width="480" alt="mock light payroll.income-tax"></td>
<td><img src="app-captures/light/payroll.income-tax.webp" width="480" alt="app light payroll.income-tax"></td>
</tr>
</table>

## light / gst-registrations.added

SSIM 0.6488

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst-registrations.added.webp" width="480" alt="mock light gst-registrations.added"></td>
<td><img src="app-captures/light/gst-registrations.added.webp" width="480" alt="app light gst-registrations.added"></td>
</tr>
</table>

## hc / einvoice.settings

SSIM 0.6488

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/einvoice.settings.webp" width="480" alt="mock hc einvoice.settings"></td>
<td><img src="app-captures/hc/einvoice.settings.webp" width="480" alt="app hc einvoice.settings"></td>
</tr>
</table>

## light / backup.default

SSIM 0.6488

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.default.webp" width="480" alt="mock light backup.default"></td>
<td><img src="app-captures/light/backup.default.webp" width="480" alt="app light backup.default"></td>
</tr>
</table>

## hc / sales-invoice.export-service

SSIM 0.6492

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.export-service.webp" width="480" alt="mock hc sales-invoice.export-service"></td>
<td><img src="app-captures/hc/sales-invoice.export-service.webp" width="480" alt="app hc sales-invoice.export-service"></td>
</tr>
</table>

## hc / stock-journal.transfer

SSIM 0.6495

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.transfer.webp" width="480" alt="mock hc stock-journal.transfer"></td>
<td><img src="app-captures/hc/stock-journal.transfer.webp" width="480" alt="app hc stock-journal.transfer"></td>
</tr>
</table>

## dark / sales-invoice.mode-list

SSIM 0.6496

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.mode-list.webp" width="480" alt="mock dark sales-invoice.mode-list"></td>
<td><img src="app-captures/dark/sales-invoice.mode-list.webp" width="480" alt="app dark sales-invoice.mode-list"></td>
</tr>
</table>

## light / sales-invoice.alter

SSIM 0.6496

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.alter.webp" width="480" alt="mock light sales-invoice.alter"></td>
<td><img src="app-captures/light/sales-invoice.alter.webp" width="480" alt="app light sales-invoice.alter"></td>
</tr>
</table>

## dark / sales-invoice.cost-category-pick

SSIM 0.6496

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.cost-category-pick.webp" width="480" alt="mock dark sales-invoice.cost-category-pick"></td>
<td><img src="app-captures/dark/sales-invoice.cost-category-pick.webp" width="480" alt="app dark sales-invoice.cost-category-pick"></td>
</tr>
</table>

## dark / trial-balance.auto-column

SSIM 0.6497

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/trial-balance.auto-column.webp" width="480" alt="mock dark trial-balance.auto-column"></td>
<td><img src="app-captures/dark/trial-balance.auto-column.webp" width="480" alt="app dark trial-balance.auto-column"></td>
</tr>
</table>

## light / balance-sheet.voucher-irn-type

SSIM 0.6497

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-irn-type.webp" width="480" alt="mock light balance-sheet.voucher-irn-type"></td>
<td><img src="app-captures/light/balance-sheet.voucher-irn-type.webp" width="480" alt="app light balance-sheet.voucher-irn-type"></td>
</tr>
</table>

## hc / tds.details-government

SSIM 0.6499

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.details-government.webp" width="480" alt="mock hc tds.details-government"></td>
<td><img src="app-captures/hc/tds.details-government.webp" width="480" alt="app hc tds.details-government"></td>
</tr>
</table>

## light / balance-sheet.voucher-ewb-cancel

SSIM 0.6499

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-ewb-cancel.webp" width="480" alt="mock light balance-sheet.voucher-ewb-cancel"></td>
<td><img src="app-captures/light/balance-sheet.voucher-ewb-cancel.webp" width="480" alt="app light balance-sheet.voucher-ewb-cancel"></td>
</tr>
</table>

## light / ai.ask.result

SSIM 0.6505

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.ask.result.webp" width="480" alt="mock light ai.ask.result"></td>
<td><img src="app-captures/light/ai.ask.result.webp" width="480" alt="app light ai.ask.result"></td>
</tr>
</table>

## light / ai.ai-settings.cloud-edit

SSIM 0.6506

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.ai-settings.cloud-edit.webp" width="480" alt="mock light ai.ai-settings.cloud-edit"></td>
<td><img src="app-captures/light/ai.ai-settings.cloud-edit.webp" width="480" alt="app light ai.ai-settings.cloud-edit"></td>
</tr>
</table>

## hc / balance-sheet.group-auto-column

SSIM 0.6510

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.group-auto-column.webp" width="480" alt="mock hc balance-sheet.group-auto-column"></td>
<td><img src="app-captures/hc/balance-sheet.group-auto-column.webp" width="480" alt="app hc balance-sheet.group-auto-column"></td>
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

## light / home.new-tab

SSIM 0.6514

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.new-tab.webp" width="480" alt="mock light home.new-tab"></td>
<td><img src="app-captures/light/home.new-tab.webp" width="480" alt="app light home.new-tab"></td>
</tr>
</table>

## dark / sales-invoice.alter-cash

SSIM 0.6515

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.alter-cash.webp" width="480" alt="mock dark sales-invoice.alter-cash"></td>
<td><img src="app-captures/dark/sales-invoice.alter-cash.webp" width="480" alt="app dark sales-invoice.alter-cash"></td>
</tr>
</table>

## light / backup.updates-available

SSIM 0.6515

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.updates-available.webp" width="480" alt="mock light backup.updates-available"></td>
<td><img src="app-captures/light/backup.updates-available.webp" width="480" alt="app light backup.updates-available"></td>
</tr>
</table>

## hc / purchase.reverse-charge-item

SSIM 0.6518

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/purchase.reverse-charge-item.webp" width="480" alt="mock hc purchase.reverse-charge-item"></td>
<td><img src="app-captures/hc/purchase.reverse-charge-item.webp" width="480" alt="app hc purchase.reverse-charge-item"></td>
</tr>
</table>

## dark / party-docs.done

SSIM 0.6518

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/party-docs.done.webp" width="480" alt="mock dark party-docs.done"></td>
<td><img src="app-captures/dark/party-docs.done.webp" width="480" alt="app dark party-docs.done"></td>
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

## hc / security.off-confirm

SSIM 0.6519

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.off-confirm.webp" width="480" alt="mock hc security.off-confirm"></td>
<td><img src="app-captures/hc/security.off-confirm.webp" width="480" alt="app hc security.off-confirm"></td>
</tr>
</table>

## dark / import.port-error

SSIM 0.6519

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.port-error.webp" width="480" alt="mock dark import.port-error"></td>
<td><img src="app-captures/dark/import.port-error.webp" width="480" alt="app dark import.port-error"></td>
</tr>
</table>

## hc / sales-invoice.b2c

SSIM 0.6521

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.b2c.webp" width="480" alt="mock hc sales-invoice.b2c"></td>
<td><img src="app-captures/hc/sales-invoice.b2c.webp" width="480" alt="app hc sales-invoice.b2c"></td>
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

## light / party-docs.done

SSIM 0.6523

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/party-docs.done.webp" width="480" alt="mock light party-docs.done"></td>
<td><img src="app-captures/light/party-docs.done.webp" width="480" alt="app light party-docs.done"></td>
</tr>
</table>

## light / payroll.statutory

SSIM 0.6527

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.statutory.webp" width="480" alt="mock light payroll.statutory"></td>
<td><img src="app-captures/light/payroll.statutory.webp" width="480" alt="app light payroll.statutory"></td>
</tr>
</table>

## light / sales-invoice.print-preview

SSIM 0.6529

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.print-preview.webp" width="480" alt="mock light sales-invoice.print-preview"></td>
<td><img src="app-captures/light/sales-invoice.print-preview.webp" width="480" alt="app light sales-invoice.print-preview"></td>
</tr>
</table>

## dark / home.new-tab

SSIM 0.6529

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.new-tab.webp" width="480" alt="mock dark home.new-tab"></td>
<td><img src="app-captures/dark/home.new-tab.webp" width="480" alt="app dark home.new-tab"></td>
</tr>
</table>

## light / sales-invoice.tcs

SSIM 0.6532

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.tcs.webp" width="480" alt="mock light sales-invoice.tcs"></td>
<td><img src="app-captures/light/sales-invoice.tcs.webp" width="480" alt="app light sales-invoice.tcs"></td>
</tr>
</table>

## hc / ai.purchase-bill.cloud-reading

SSIM 0.6533

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.purchase-bill.cloud-reading.webp" width="480" alt="mock hc ai.purchase-bill.cloud-reading"></td>
<td><img src="app-captures/hc/ai.purchase-bill.cloud-reading.webp" width="480" alt="app hc ai.purchase-bill.cloud-reading"></td>
</tr>
</table>

## hc / start.opening

SSIM 0.6536

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/start.opening.webp" width="480" alt="mock hc start.opening"></td>
<td><img src="app-captures/hc/start.opening.webp" width="480" alt="app hc start.opening"></td>
</tr>
</table>

## light / bank.brs-exported

SSIM 0.6539

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank.brs-exported.webp" width="480" alt="mock light bank.brs-exported"></td>
<td><img src="app-captures/light/bank.brs-exported.webp" width="480" alt="app light bank.brs-exported"></td>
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

## light / import.port-error

SSIM 0.6542

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.port-error.webp" width="480" alt="mock light import.port-error"></td>
<td><img src="app-captures/light/import.port-error.webp" width="480" alt="app light import.port-error"></td>
</tr>
</table>

## dark / import.validation-error

SSIM 0.6543

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.validation-error.webp" width="480" alt="mock dark import.validation-error"></td>
<td><img src="app-captures/dark/import.validation-error.webp" width="480" alt="app dark import.validation-error"></td>
</tr>
</table>

## hc / balance-sheet.ledger

SSIM 0.6546

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.ledger.webp" width="480" alt="mock hc balance-sheet.ledger"></td>
<td><img src="app-captures/hc/balance-sheet.ledger.webp" width="480" alt="app hc balance-sheet.ledger"></td>
</tr>
</table>

## hc / stock-journal.production

SSIM 0.6548

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.production.webp" width="480" alt="mock hc stock-journal.production"></td>
<td><img src="app-captures/hc/stock-journal.production.webp" width="480" alt="app hc stock-journal.production"></td>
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

## hc / palette.search

SSIM 0.6555

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/palette.search.webp" width="480" alt="mock hc palette.search"></td>
<td><img src="app-captures/hc/palette.search.webp" width="480" alt="app hc palette.search"></td>
</tr>
</table>

## light / hi.sales-invoice.print-preview

SSIM 0.6556

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.sales-invoice.print-preview.webp" width="480" alt="mock light hi.sales-invoice.print-preview"></td>
<td><img src="app-captures/light/hi.sales-invoice.print-preview.webp" width="480" alt="app light hi.sales-invoice.print-preview"></td>
</tr>
</table>

## dark / home.gst-unsupported

SSIM 0.6557

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.gst-unsupported.webp" width="480" alt="mock dark home.gst-unsupported"></td>
<td><img src="app-captures/dark/home.gst-unsupported.webp" width="480" alt="app dark home.gst-unsupported"></td>
</tr>
</table>

## light / payment.alter-cost-categories

SSIM 0.6560

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.alter-cost-categories.webp" width="480" alt="mock light payment.alter-cost-categories"></td>
<td><img src="app-captures/light/payment.alter-cost-categories.webp" width="480" alt="app light payment.alter-cost-categories"></td>
</tr>
</table>

## dark / balance-sheet.ledger-daily-configure

SSIM 0.6563

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-daily-configure.webp" width="480" alt="mock dark balance-sheet.ledger-daily-configure"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-daily-configure.webp" width="480" alt="app dark balance-sheet.ledger-daily-configure"></td>
</tr>
</table>

## hc / journal.tds

SSIM 0.6563

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.tds.webp" width="480" alt="mock hc journal.tds"></td>
<td><img src="app-captures/hc/journal.tds.webp" width="480" alt="app hc journal.tds"></td>
</tr>
</table>

## light / import.validation-error

SSIM 0.6564

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.validation-error.webp" width="480" alt="mock light import.validation-error"></td>
<td><img src="app-captures/light/import.validation-error.webp" width="480" alt="app light import.validation-error"></td>
</tr>
</table>

## light / profit-and-loss.detailed

SSIM 0.6565

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.detailed.webp" width="480" alt="mock light profit-and-loss.detailed"></td>
<td><img src="app-captures/light/profit-and-loss.detailed.webp" width="480" alt="app light profit-and-loss.detailed"></td>
</tr>
</table>

## light / home.theme-menu

SSIM 0.6565

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.theme-menu.webp" width="480" alt="mock light home.theme-menu"></td>
<td><img src="app-captures/light/home.theme-menu.webp" width="480" alt="app light home.theme-menu"></td>
</tr>
</table>

## dark / sales-invoice.multi-user

SSIM 0.6565

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.multi-user.webp" width="480" alt="mock dark sales-invoice.multi-user"></td>
<td><img src="app-captures/dark/sales-invoice.multi-user.webp" width="480" alt="app dark sales-invoice.multi-user"></td>
</tr>
</table>

## hc / stock-journal.manual-override

SSIM 0.6568

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.manual-override.webp" width="480" alt="mock hc stock-journal.manual-override"></td>
<td><img src="app-captures/hc/stock-journal.manual-override.webp" width="480" alt="app hc stock-journal.manual-override"></td>
</tr>
</table>

## dark / gst-registrations.added

SSIM 0.6569

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst-registrations.added.webp" width="480" alt="mock dark gst-registrations.added"></td>
<td><img src="app-captures/dark/gst-registrations.added.webp" width="480" alt="app dark gst-registrations.added"></td>
</tr>
</table>

## hc / import.wizard-pull-cancelling

SSIM 0.6570

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.wizard-pull-cancelling.webp" width="480" alt="mock hc import.wizard-pull-cancelling"></td>
<td><img src="app-captures/hc/import.wizard-pull-cancelling.webp" width="480" alt="app hc import.wizard-pull-cancelling"></td>
</tr>
</table>

## dark / payroll.statutory

SSIM 0.6572

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.statutory.webp" width="480" alt="mock dark payroll.statutory"></td>
<td><img src="app-captures/dark/payroll.statutory.webp" width="480" alt="app dark payroll.statutory"></td>
</tr>
</table>

## hc / purchase.default

SSIM 0.6575

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/purchase.default.webp" width="480" alt="mock hc purchase.default"></td>
<td><img src="app-captures/hc/purchase.default.webp" width="480" alt="app hc purchase.default"></td>
</tr>
</table>

## dark / sales-invoice.default

SSIM 0.6579

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.default.webp" width="480" alt="mock dark sales-invoice.default"></td>
<td><img src="app-captures/dark/sales-invoice.default.webp" width="480" alt="app dark sales-invoice.default"></td>
</tr>
</table>

## hc / import.wizard-pulling

SSIM 0.6580

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.wizard-pulling.webp" width="480" alt="mock hc import.wizard-pulling"></td>
<td><img src="app-captures/hc/import.wizard-pulling.webp" width="480" alt="app hc import.wizard-pulling"></td>
</tr>
</table>

## light / receipt.alter-reconciled

SSIM 0.6582

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/receipt.alter-reconciled.webp" width="480" alt="mock light receipt.alter-reconciled"></td>
<td><img src="app-captures/light/receipt.alter-reconciled.webp" width="480" alt="app light receipt.alter-reconciled"></td>
</tr>
</table>

## light / einvoice.default

SSIM 0.6584

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/einvoice.default.webp" width="480" alt="mock light einvoice.default"></td>
<td><img src="app-captures/light/einvoice.default.webp" width="480" alt="app light einvoice.default"></td>
</tr>
</table>

## light / tds.tcs-role

SSIM 0.6585

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.tcs-role.webp" width="480" alt="mock light tds.tcs-role"></td>
<td><img src="app-captures/light/tds.tcs-role.webp" width="480" alt="app light tds.tcs-role"></td>
</tr>
</table>

## dark / hi.sales-invoice.default

SSIM 0.6588

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.sales-invoice.default.webp" width="480" alt="mock dark hi.sales-invoice.default"></td>
<td><img src="app-captures/dark/hi.sales-invoice.default.webp" width="480" alt="app dark hi.sales-invoice.default"></td>
</tr>
</table>

## hc / palette.voucher

SSIM 0.6589

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/palette.voucher.webp" width="480" alt="mock hc palette.voucher"></td>
<td><img src="app-captures/hc/palette.voucher.webp" width="480" alt="app hc palette.voucher"></td>
</tr>
</table>

## dark / profit-and-loss.print-busy

SSIM 0.6591

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.print-busy.webp" width="480" alt="mock dark profit-and-loss.print-busy"></td>
<td><img src="app-captures/dark/profit-and-loss.print-busy.webp" width="480" alt="app dark profit-and-loss.print-busy"></td>
</tr>
</table>

## dark / home.theme-menu

SSIM 0.6595

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.theme-menu.webp" width="480" alt="mock dark home.theme-menu"></td>
<td><img src="app-captures/dark/home.theme-menu.webp" width="480" alt="app dark home.theme-menu"></td>
</tr>
</table>

## light / backup.backed-up

SSIM 0.6595

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.backed-up.webp" width="480" alt="mock light backup.backed-up"></td>
<td><img src="app-captures/light/backup.backed-up.webp" width="480" alt="app light backup.backed-up"></td>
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

## hc / journal.tds-abroad

SSIM 0.6596

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.tds-abroad.webp" width="480" alt="mock hc journal.tds-abroad"></td>
<td><img src="app-captures/hc/journal.tds-abroad.webp" width="480" alt="app hc journal.tds-abroad"></td>
</tr>
</table>

## hc / journal.print-preview

SSIM 0.6599

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.print-preview.webp" width="480" alt="mock hc journal.print-preview"></td>
<td><img src="app-captures/hc/journal.print-preview.webp" width="480" alt="app hc journal.print-preview"></td>
</tr>
</table>

## light / profit-and-loss.print-sent

SSIM 0.6601

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.print-sent.webp" width="480" alt="mock light profit-and-loss.print-sent"></td>
<td><img src="app-captures/light/profit-and-loss.print-sent.webp" width="480" alt="app light profit-and-loss.print-sent"></td>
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

## dark / tds.tcs-role

SSIM 0.6602

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.tcs-role.webp" width="480" alt="mock dark tds.tcs-role"></td>
<td><img src="app-captures/dark/tds.tcs-role.webp" width="480" alt="app dark tds.tcs-role"></td>
</tr>
</table>

## hc / sales-invoice.loading

SSIM 0.6605

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.loading.webp" width="480" alt="mock hc sales-invoice.loading"></td>
<td><img src="app-captures/hc/sales-invoice.loading.webp" width="480" alt="app hc sales-invoice.loading"></td>
</tr>
</table>

## light / balance-sheet.auto-column

SSIM 0.6606

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.auto-column.webp" width="480" alt="mock light balance-sheet.auto-column"></td>
<td><img src="app-captures/light/balance-sheet.auto-column.webp" width="480" alt="app light balance-sheet.auto-column"></td>
</tr>
</table>

## light / home.gst-unsupported

SSIM 0.6607

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.gst-unsupported.webp" width="480" alt="mock light home.gst-unsupported"></td>
<td><img src="app-captures/light/home.gst-unsupported.webp" width="480" alt="app light home.gst-unsupported"></td>
</tr>
</table>

## light / sales-invoice.as-voucher-cost-centres

SSIM 0.6607

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.as-voucher-cost-centres.webp" width="480" alt="mock light sales-invoice.as-voucher-cost-centres"></td>
<td><img src="app-captures/light/sales-invoice.as-voucher-cost-centres.webp" width="480" alt="app light sales-invoice.as-voucher-cost-centres"></td>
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

## light / payment.advance-tds-below

SSIM 0.6610

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.advance-tds-below.webp" width="480" alt="mock light payment.advance-tds-below"></td>
<td><img src="app-captures/light/payment.advance-tds-below.webp" width="480" alt="app light payment.advance-tds-below"></td>
</tr>
</table>

## light / payment.advance-tds

SSIM 0.6610

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.advance-tds.webp" width="480" alt="mock light payment.advance-tds"></td>
<td><img src="app-captures/light/payment.advance-tds.webp" width="480" alt="app light payment.advance-tds"></td>
</tr>
</table>

## hc / payroll.employee-multi-create

SSIM 0.6611

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.employee-multi-create.webp" width="480" alt="mock hc payroll.employee-multi-create"></td>
<td><img src="app-captures/hc/payroll.employee-multi-create.webp" width="480" alt="app hc payroll.employee-multi-create"></td>
</tr>
</table>

## light / balance-sheet.voucher-irn-refused

SSIM 0.6611

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-irn-refused.webp" width="480" alt="mock light balance-sheet.voucher-irn-refused"></td>
<td><img src="app-captures/light/balance-sheet.voucher-irn-refused.webp" width="480" alt="app light balance-sheet.voucher-irn-refused"></td>
</tr>
</table>

## hc / bom.default

SSIM 0.6612

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bom.default.webp" width="480" alt="mock hc bom.default"></td>
<td><img src="app-captures/hc/bom.default.webp" width="480" alt="app hc bom.default"></td>
</tr>
</table>

## light / keys.standard

SSIM 0.6613

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/keys.standard.webp" width="480" alt="mock light keys.standard"></td>
<td><img src="app-captures/light/keys.standard.webp" width="480" alt="app light keys.standard"></td>
</tr>
</table>

## dark / tds.tcs-details

SSIM 0.6614

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.tcs-details.webp" width="480" alt="mock dark tds.tcs-details"></td>
<td><img src="app-captures/dark/tds.tcs-details.webp" width="480" alt="app dark tds.tcs-details"></td>
</tr>
</table>

## dark / sales-invoice.as-voucher-cost-centres

SSIM 0.6617

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.as-voucher-cost-centres.webp" width="480" alt="mock dark sales-invoice.as-voucher-cost-centres"></td>
<td><img src="app-captures/dark/sales-invoice.as-voucher-cost-centres.webp" width="480" alt="app dark sales-invoice.as-voucher-cost-centres"></td>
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

## light / balance-sheet.voucher-irn-cancel

SSIM 0.6619

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-irn-cancel.webp" width="480" alt="mock light balance-sheet.voucher-irn-cancel"></td>
<td><img src="app-captures/light/balance-sheet.voucher-irn-cancel.webp" width="480" alt="app light balance-sheet.voucher-irn-cancel"></td>
</tr>
</table>

## light / home.ai-off

SSIM 0.6621

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.ai-off.webp" width="480" alt="mock light home.ai-off"></td>
<td><img src="app-captures/light/home.ai-off.webp" width="480" alt="app light home.ai-off"></td>
</tr>
</table>

## light / home.default

SSIM 0.6621

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.default.webp" width="480" alt="mock light home.default"></td>
<td><img src="app-captures/light/home.default.webp" width="480" alt="app light home.default"></td>
</tr>
</table>

## light / balance-sheet.voucher-einvoice-exported

SSIM 0.6622

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-einvoice-exported.webp" width="480" alt="mock light balance-sheet.voucher-einvoice-exported"></td>
<td><img src="app-captures/light/balance-sheet.voucher-einvoice-exported.webp" width="480" alt="app light balance-sheet.voucher-einvoice-exported"></td>
</tr>
</table>

## hc / payroll.pay-head-refused

SSIM 0.6629

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.pay-head-refused.webp" width="480" alt="mock hc payroll.pay-head-refused"></td>
<td><img src="app-captures/hc/payroll.pay-head-refused.webp" width="480" alt="app hc payroll.pay-head-refused"></td>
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

## light / home.host-sign-in

SSIM 0.6630

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.host-sign-in.webp" width="480" alt="mock light home.host-sign-in"></td>
<td><img src="app-captures/light/home.host-sign-in.webp" width="480" alt="app light home.host-sign-in"></td>
</tr>
</table>

## light / gst.recon-explain

SSIM 0.6631

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.recon-explain.webp" width="480" alt="mock light gst.recon-explain"></td>
<td><img src="app-captures/light/gst.recon-explain.webp" width="480" alt="app light gst.recon-explain"></td>
</tr>
</table>

## hc / price-list.default

SSIM 0.6631

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/price-list.default.webp" width="480" alt="mock hc price-list.default"></td>
<td><img src="app-captures/hc/price-list.default.webp" width="480" alt="app hc price-list.default"></td>
</tr>
</table>

## light / profit-and-loss.print-failed

SSIM 0.6631

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.print-failed.webp" width="480" alt="mock light profit-and-loss.print-failed"></td>
<td><img src="app-captures/light/profit-and-loss.print-failed.webp" width="480" alt="app light profit-and-loss.print-failed"></td>
</tr>
</table>

## light / outstanding.receivables

SSIM 0.6632

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/outstanding.receivables.webp" width="480" alt="mock light outstanding.receivables"></td>
<td><img src="app-captures/light/outstanding.receivables.webp" width="480" alt="app light outstanding.receivables"></td>
</tr>
</table>

## hc / palette.no-results

SSIM 0.6632

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/palette.no-results.webp" width="480" alt="mock hc palette.no-results"></td>
<td><img src="app-captures/hc/palette.no-results.webp" width="480" alt="app hc palette.no-results"></td>
</tr>
</table>

## dark / sales-invoice.gst-inter-state

SSIM 0.6634

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.gst-inter-state.webp" width="480" alt="mock dark sales-invoice.gst-inter-state"></td>
<td><img src="app-captures/dark/sales-invoice.gst-inter-state.webp" width="480" alt="app dark sales-invoice.gst-inter-state"></td>
</tr>
</table>

## dark / journal.print-preview

SSIM 0.6634

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.print-preview.webp" width="480" alt="mock dark journal.print-preview"></td>
<td><img src="app-captures/dark/journal.print-preview.webp" width="480" alt="app dark journal.print-preview"></td>
</tr>
</table>

## dark / payment.alter-cost-categories

SSIM 0.6635

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payment.alter-cost-categories.webp" width="480" alt="mock dark payment.alter-cost-categories"></td>
<td><img src="app-captures/dark/payment.alter-cost-categories.webp" width="480" alt="app dark payment.alter-cost-categories"></td>
</tr>
</table>

## dark / home.host-sign-in

SSIM 0.6638

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.host-sign-in.webp" width="480" alt="mock dark home.host-sign-in"></td>
<td><img src="app-captures/dark/home.host-sign-in.webp" width="480" alt="app dark home.host-sign-in"></td>
</tr>
</table>

## dark / sales-invoice.tcs

SSIM 0.6639

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.tcs.webp" width="480" alt="mock dark sales-invoice.tcs"></td>
<td><img src="app-captures/dark/sales-invoice.tcs.webp" width="480" alt="app dark sales-invoice.tcs"></td>
</tr>
</table>

## light / gst.gstr1-quarterly

SSIM 0.6644

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.gstr1-quarterly.webp" width="480" alt="mock light gst.gstr1-quarterly"></td>
<td><img src="app-captures/light/gst.gstr1-quarterly.webp" width="480" alt="app light gst.gstr1-quarterly"></td>
</tr>
</table>

## dark / keys.standard

SSIM 0.6646

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/keys.standard.webp" width="480" alt="mock dark keys.standard"></td>
<td><img src="app-captures/dark/keys.standard.webp" width="480" alt="app dark keys.standard"></td>
</tr>
</table>

## dark / sales-invoice.alter

SSIM 0.6650

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.alter.webp" width="480" alt="mock dark sales-invoice.alter"></td>
<td><img src="app-captures/dark/sales-invoice.alter.webp" width="480" alt="app dark sales-invoice.alter"></td>
</tr>
</table>

## hc / stock-journal.alter-godowns

SSIM 0.6650

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.alter-godowns.webp" width="480" alt="mock hc stock-journal.alter-godowns"></td>
<td><img src="app-captures/hc/stock-journal.alter-godowns.webp" width="480" alt="app hc stock-journal.alter-godowns"></td>
</tr>
</table>

## dark / home.ai-off

SSIM 0.6650

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.ai-off.webp" width="480" alt="mock dark home.ai-off"></td>
<td><img src="app-captures/dark/home.ai-off.webp" width="480" alt="app dark home.ai-off"></td>
</tr>
</table>

## dark / home.default

SSIM 0.6650

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.default.webp" width="480" alt="mock dark home.default"></td>
<td><img src="app-captures/dark/home.default.webp" width="480" alt="app dark home.default"></td>
</tr>
</table>

## hc / stock-journal.alter-alloc-rate

SSIM 0.6651

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.alter-alloc-rate.webp" width="480" alt="mock hc stock-journal.alter-alloc-rate"></td>
<td><img src="app-captures/hc/stock-journal.alter-alloc-rate.webp" width="480" alt="app hc stock-journal.alter-alloc-rate"></td>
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

## light / keys.standard-in-use

SSIM 0.6657

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/keys.standard-in-use.webp" width="480" alt="mock light keys.standard-in-use"></td>
<td><img src="app-captures/light/keys.standard-in-use.webp" width="480" alt="app light keys.standard-in-use"></td>
</tr>
</table>

## dark / gst.recon-explain

SSIM 0.6658

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.recon-explain.webp" width="480" alt="mock dark gst.recon-explain"></td>
<td><img src="app-captures/dark/gst.recon-explain.webp" width="480" alt="app dark gst.recon-explain"></td>
</tr>
</table>

## light / sales-invoice.export-port-error

SSIM 0.6661

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.export-port-error.webp" width="480" alt="mock light sales-invoice.export-port-error"></td>
<td><img src="app-captures/light/sales-invoice.export-port-error.webp" width="480" alt="app light sales-invoice.export-port-error"></td>
</tr>
</table>

## dark / outstanding.receivables

SSIM 0.6662

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/outstanding.receivables.webp" width="480" alt="mock dark outstanding.receivables"></td>
<td><img src="app-captures/dark/outstanding.receivables.webp" width="480" alt="app dark outstanding.receivables"></td>
</tr>
</table>

## light / backup.weekly-days

SSIM 0.6663

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.weekly-days.webp" width="480" alt="mock light backup.weekly-days"></td>
<td><img src="app-captures/light/backup.weekly-days.webp" width="480" alt="app light backup.weekly-days"></td>
</tr>
</table>

## hc / party-docs.reminder

SSIM 0.6664

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/party-docs.reminder.webp" width="480" alt="mock hc party-docs.reminder"></td>
<td><img src="app-captures/hc/party-docs.reminder.webp" width="480" alt="app hc party-docs.reminder"></td>
</tr>
</table>

## hc / stock-note.against-order

SSIM 0.6668

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.against-order.webp" width="480" alt="mock hc stock-note.against-order"></td>
<td><img src="app-captures/hc/stock-note.against-order.webp" width="480" alt="app hc stock-note.against-order"></td>
</tr>
</table>

## hc / voucher-type-pick.other

SSIM 0.6669

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/voucher-type-pick.other.webp" width="480" alt="mock hc voucher-type-pick.other"></td>
<td><img src="app-captures/hc/voucher-type-pick.other.webp" width="480" alt="app hc voucher-type-pick.other"></td>
</tr>
</table>

## light / import.checking

SSIM 0.6671

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.checking.webp" width="480" alt="mock light import.checking"></td>
<td><img src="app-captures/light/import.checking.webp" width="480" alt="app light import.checking"></td>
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

## light / balance-sheet.voucher-price-level

SSIM 0.6674

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-price-level.webp" width="480" alt="mock light balance-sheet.voucher-price-level"></td>
<td><img src="app-captures/light/balance-sheet.voucher-price-level.webp" width="480" alt="app light balance-sheet.voucher-price-level"></td>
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

## hc / journal.bill-wise

SSIM 0.6675

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.bill-wise.webp" width="480" alt="mock hc journal.bill-wise"></td>
<td><img src="app-captures/hc/journal.bill-wise.webp" width="480" alt="app hc journal.bill-wise"></td>
</tr>
</table>

## hc / funds-flow.default

SSIM 0.6676

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/funds-flow.default.webp" width="480" alt="mock hc funds-flow.default"></td>
<td><img src="app-captures/hc/funds-flow.default.webp" width="480" alt="app hc funds-flow.default"></td>
</tr>
</table>

## light / backup.monthly-dates

SSIM 0.6676

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.monthly-dates.webp" width="480" alt="mock light backup.monthly-dates"></td>
<td><img src="app-captures/light/backup.monthly-dates.webp" width="480" alt="app light backup.monthly-dates"></td>
</tr>
</table>

## dark / import.checking

SSIM 0.6679

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.checking.webp" width="480" alt="mock dark import.checking"></td>
<td><img src="app-captures/dark/import.checking.webp" width="480" alt="app dark import.checking"></td>
</tr>
</table>

## light / balance-sheet.voucher-irn-cancelled

SSIM 0.6680

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-irn-cancelled.webp" width="480" alt="mock light balance-sheet.voucher-irn-cancelled"></td>
<td><img src="app-captures/light/balance-sheet.voucher-irn-cancelled.webp" width="480" alt="app light balance-sheet.voucher-irn-cancelled"></td>
</tr>
</table>

## light / sales-invoice.export

SSIM 0.6681

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.export.webp" width="480" alt="mock light sales-invoice.export"></td>
<td><img src="app-captures/light/sales-invoice.export.webp" width="480" alt="app light sales-invoice.export"></td>
</tr>
</table>

## hc / cash-flow.default

SSIM 0.6681

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cash-flow.default.webp" width="480" alt="mock hc cash-flow.default"></td>
<td><img src="app-captures/hc/cash-flow.default.webp" width="480" alt="app hc cash-flow.default"></td>
</tr>
</table>

## hc / home.loading

SSIM 0.6683

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.loading.webp" width="480" alt="mock hc home.loading"></td>
<td><img src="app-captures/hc/home.loading.webp" width="480" alt="app hc home.loading"></td>
</tr>
</table>

## hc / sales-invoice.saved

SSIM 0.6685

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.saved.webp" width="480" alt="mock hc sales-invoice.saved"></td>
<td><img src="app-captures/hc/sales-invoice.saved.webp" width="480" alt="app hc sales-invoice.saved"></td>
</tr>
</table>

## light / godown-summary.detailed

SSIM 0.6689

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/godown-summary.detailed.webp" width="480" alt="mock light godown-summary.detailed"></td>
<td><img src="app-captures/light/godown-summary.detailed.webp" width="480" alt="app light godown-summary.detailed"></td>
</tr>
</table>

## light / balance-sheet.voucher-ewb-extend

SSIM 0.6689

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-ewb-extend.webp" width="480" alt="mock light balance-sheet.voucher-ewb-extend"></td>
<td><img src="app-captures/light/balance-sheet.voucher-ewb-extend.webp" width="480" alt="app light balance-sheet.voucher-ewb-extend"></td>
</tr>
</table>

## dark / keys.standard-in-use

SSIM 0.6689

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/keys.standard-in-use.webp" width="480" alt="mock dark keys.standard-in-use"></td>
<td><img src="app-captures/dark/keys.standard-in-use.webp" width="480" alt="app dark keys.standard-in-use"></td>
</tr>
</table>

## dark / gst.gstr1-quarterly

SSIM 0.6691

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.gstr1-quarterly.webp" width="480" alt="mock dark gst.gstr1-quarterly"></td>
<td><img src="app-captures/dark/gst.gstr1-quarterly.webp" width="480" alt="app dark gst.gstr1-quarterly"></td>
</tr>
</table>

## light / stock-journal.manufacture

SSIM 0.6691

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.manufacture.webp" width="480" alt="mock light stock-journal.manufacture"></td>
<td><img src="app-captures/light/stock-journal.manufacture.webp" width="480" alt="app light stock-journal.manufacture"></td>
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

## light / import.running

SSIM 0.6698

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.running.webp" width="480" alt="mock light import.running"></td>
<td><img src="app-captures/light/import.running.webp" width="480" alt="app light import.running"></td>
</tr>
</table>

## light / payroll.pay-head-attendance

SSIM 0.6700

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.pay-head-attendance.webp" width="480" alt="mock light payroll.pay-head-attendance"></td>
<td><img src="app-captures/light/payroll.pay-head-attendance.webp" width="480" alt="app light payroll.pay-head-attendance"></td>
</tr>
</table>

## light / payment.advance-tds-gst

SSIM 0.6701

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.advance-tds-gst.webp" width="480" alt="mock light payment.advance-tds-gst"></td>
<td><img src="app-captures/light/payment.advance-tds-gst.webp" width="480" alt="app light payment.advance-tds-gst"></td>
</tr>
</table>

## light / ai.quick-entry.unknown-ledger

SSIM 0.6701

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.quick-entry.unknown-ledger.webp" width="480" alt="mock light ai.quick-entry.unknown-ledger"></td>
<td><img src="app-captures/light/ai.quick-entry.unknown-ledger.webp" width="480" alt="app light ai.quick-entry.unknown-ledger"></td>
</tr>
</table>

## hc / palette.default

SSIM 0.6702

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/palette.default.webp" width="480" alt="mock hc palette.default"></td>
<td><img src="app-captures/hc/palette.default.webp" width="480" alt="app hc palette.default"></td>
</tr>
</table>

## light / bank.brs

SSIM 0.6702

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank.brs.webp" width="480" alt="mock light bank.brs"></td>
<td><img src="app-captures/light/bank.brs.webp" width="480" alt="app light bank.brs"></td>
</tr>
</table>

## dark / import.running

SSIM 0.6709

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.running.webp" width="480" alt="mock dark import.running"></td>
<td><img src="app-captures/dark/import.running.webp" width="480" alt="app dark import.running"></td>
</tr>
</table>

## light / sales-invoice.b2c

SSIM 0.6710

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.b2c.webp" width="480" alt="mock light sales-invoice.b2c"></td>
<td><img src="app-captures/light/sales-invoice.b2c.webp" width="480" alt="app light sales-invoice.b2c"></td>
</tr>
</table>

## light / gst.gstr1-correction

SSIM 0.6712

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.gstr1-correction.webp" width="480" alt="mock light gst.gstr1-correction"></td>
<td><img src="app-captures/light/gst.gstr1-correction.webp" width="480" alt="app light gst.gstr1-correction"></td>
</tr>
</table>

## hc / stock-note.preclose

SSIM 0.6714

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.preclose.webp" width="480" alt="mock hc stock-note.preclose"></td>
<td><img src="app-captures/hc/stock-note.preclose.webp" width="480" alt="app hc stock-note.preclose"></td>
</tr>
</table>

## light / balance-sheet.voucher-ewb-partb

SSIM 0.6714

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-ewb-partb.webp" width="480" alt="mock light balance-sheet.voucher-ewb-partb"></td>
<td><img src="app-captures/light/balance-sheet.voucher-ewb-partb.webp" width="480" alt="app light balance-sheet.voucher-ewb-partb"></td>
</tr>
</table>

## light / sales-invoice.export-service

SSIM 0.6717

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.export-service.webp" width="480" alt="mock light sales-invoice.export-service"></td>
<td><img src="app-captures/light/sales-invoice.export-service.webp" width="480" alt="app light sales-invoice.export-service"></td>
</tr>
</table>

## hc / sales-invoice.no-gst-as-voucher

SSIM 0.6721

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.no-gst-as-voucher.webp" width="480" alt="mock hc sales-invoice.no-gst-as-voucher"></td>
<td><img src="app-captures/hc/sales-invoice.no-gst-as-voucher.webp" width="480" alt="app hc sales-invoice.no-gst-as-voucher"></td>
</tr>
</table>

## dark / payment.advance-tds-below

SSIM 0.6723

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payment.advance-tds-below.webp" width="480" alt="mock dark payment.advance-tds-below"></td>
<td><img src="app-captures/dark/payment.advance-tds-below.webp" width="480" alt="app dark payment.advance-tds-below"></td>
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

## dark / payment.advance-tds

SSIM 0.6723

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payment.advance-tds.webp" width="480" alt="mock dark payment.advance-tds"></td>
<td><img src="app-captures/dark/payment.advance-tds.webp" width="480" alt="app dark payment.advance-tds"></td>
</tr>
</table>

## hc / payroll.pay-head-computed

SSIM 0.6725

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.pay-head-computed.webp" width="480" alt="mock hc payroll.pay-head-computed"></td>
<td><img src="app-captures/hc/payroll.pay-head-computed.webp" width="480" alt="app hc payroll.pay-head-computed"></td>
</tr>
</table>

## light / tds.details

SSIM 0.6729

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.details.webp" width="480" alt="mock light tds.details"></td>
<td><img src="app-captures/light/tds.details.webp" width="480" alt="app light tds.details"></td>
</tr>
</table>

## dark / payroll.pay-head-attendance

SSIM 0.6731

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.pay-head-attendance.webp" width="480" alt="mock dark payroll.pay-head-attendance"></td>
<td><img src="app-captures/dark/payroll.pay-head-attendance.webp" width="480" alt="app dark payroll.pay-head-attendance"></td>
</tr>
</table>

## hc / balance-sheet.voucher-preclose

SSIM 0.6735

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-preclose.webp" width="480" alt="mock hc balance-sheet.voucher-preclose"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-preclose.webp" width="480" alt="app hc balance-sheet.voucher-preclose"></td>
</tr>
</table>

## hc / stock-note.manual-override

SSIM 0.6737

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.manual-override.webp" width="480" alt="mock hc stock-note.manual-override"></td>
<td><img src="app-captures/hc/stock-note.manual-override.webp" width="480" alt="app hc stock-note.manual-override"></td>
</tr>
</table>

## dark / profit-and-loss.print-failed

SSIM 0.6743

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.print-failed.webp" width="480" alt="mock dark profit-and-loss.print-failed"></td>
<td><img src="app-captures/dark/profit-and-loss.print-failed.webp" width="480" alt="app dark profit-and-loss.print-failed"></td>
</tr>
</table>

## light / ca.sheet-import

SSIM 0.6745

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ca.sheet-import.webp" width="480" alt="mock light ca.sheet-import"></td>
<td><img src="app-captures/light/ca.sheet-import.webp" width="480" alt="app light ca.sheet-import"></td>
</tr>
</table>

## light / ca.sheet-all-companies

SSIM 0.6746

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ca.sheet-all-companies.webp" width="480" alt="mock light ca.sheet-all-companies"></td>
<td><img src="app-captures/light/ca.sheet-all-companies.webp" width="480" alt="app light ca.sheet-all-companies"></td>
</tr>
</table>

## light / tds.details-government

SSIM 0.6749

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.details-government.webp" width="480" alt="mock light tds.details-government"></td>
<td><img src="app-captures/light/tds.details-government.webp" width="480" alt="app light tds.details-government"></td>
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

## light / gst.gstr1

SSIM 0.6751

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.gstr1.webp" width="480" alt="mock light gst.gstr1"></td>
<td><img src="app-captures/light/gst.gstr1.webp" width="480" alt="app light gst.gstr1"></td>
</tr>
</table>

## hc / import.wizard-file-imported

SSIM 0.6754

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.wizard-file-imported.webp" width="480" alt="mock hc import.wizard-file-imported"></td>
<td><img src="app-captures/hc/import.wizard-file-imported.webp" width="480" alt="app hc import.wizard-file-imported"></td>
</tr>
</table>

## light / keys.classic

SSIM 0.6764

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/keys.classic.webp" width="480" alt="mock light keys.classic"></td>
<td><img src="app-captures/light/keys.classic.webp" width="480" alt="app light keys.classic"></td>
</tr>
</table>

## dark / einvoice.default

SSIM 0.6767

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/einvoice.default.webp" width="480" alt="mock dark einvoice.default"></td>
<td><img src="app-captures/dark/einvoice.default.webp" width="480" alt="app dark einvoice.default"></td>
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

## light / stock-summary.provisional

SSIM 0.6775

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-summary.provisional.webp" width="480" alt="mock light stock-summary.provisional"></td>
<td><img src="app-captures/light/stock-summary.provisional.webp" width="480" alt="app light stock-summary.provisional"></td>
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

## dark / gst.gstr1-correction

SSIM 0.6781

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.gstr1-correction.webp" width="480" alt="mock dark gst.gstr1-correction"></td>
<td><img src="app-captures/dark/gst.gstr1-correction.webp" width="480" alt="app dark gst.gstr1-correction"></td>
</tr>
</table>

## dark / sales-invoice.export-port-error

SSIM 0.6786

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.export-port-error.webp" width="480" alt="mock dark sales-invoice.export-port-error"></td>
<td><img src="app-captures/dark/sales-invoice.export-port-error.webp" width="480" alt="app dark sales-invoice.export-port-error"></td>
</tr>
</table>

## dark / tds.details

SSIM 0.6787

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.details.webp" width="480" alt="mock dark tds.details"></td>
<td><img src="app-captures/dark/tds.details.webp" width="480" alt="app dark tds.details"></td>
</tr>
</table>

## light / ca.sheet-stock-items

SSIM 0.6788

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ca.sheet-stock-items.webp" width="480" alt="mock light ca.sheet-stock-items"></td>
<td><img src="app-captures/light/ca.sheet-stock-items.webp" width="480" alt="app light ca.sheet-stock-items"></td>
</tr>
</table>

## dark / trial-balance.default

SSIM 0.6788

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/trial-balance.default.webp" width="480" alt="mock dark trial-balance.default"></td>
<td><img src="app-captures/dark/trial-balance.default.webp" width="480" alt="app dark trial-balance.default"></td>
</tr>
</table>

## hc / purchase.reverse-charge-f12-yes

SSIM 0.6788

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/purchase.reverse-charge-f12-yes.webp" width="480" alt="mock hc purchase.reverse-charge-f12-yes"></td>
<td><img src="app-captures/hc/purchase.reverse-charge-f12-yes.webp" width="480" alt="app hc purchase.reverse-charge-f12-yes"></td>
</tr>
</table>

## dark / profit-and-loss.detailed

SSIM 0.6792

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.detailed.webp" width="480" alt="mock dark profit-and-loss.detailed"></td>
<td><img src="app-captures/dark/profit-and-loss.detailed.webp" width="480" alt="app dark profit-and-loss.detailed"></td>
</tr>
</table>

## dark / keys.classic

SSIM 0.6792

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/keys.classic.webp" width="480" alt="mock dark keys.classic"></td>
<td><img src="app-captures/dark/keys.classic.webp" width="480" alt="app dark keys.classic"></td>
</tr>
</table>

## dark / tds.details-government

SSIM 0.6793

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.details-government.webp" width="480" alt="mock dark tds.details-government"></td>
<td><img src="app-captures/dark/tds.details-government.webp" width="480" alt="app dark tds.details-government"></td>
</tr>
</table>

## hc / purchase.reverse-charge

SSIM 0.6795

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/purchase.reverse-charge.webp" width="480" alt="mock hc purchase.reverse-charge"></td>
<td><img src="app-captures/hc/purchase.reverse-charge.webp" width="480" alt="app hc purchase.reverse-charge"></td>
</tr>
</table>

## dark / tds.return

SSIM 0.6798

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.return.webp" width="480" alt="mock dark tds.return"></td>
<td><img src="app-captures/dark/tds.return.webp" width="480" alt="app dark tds.return"></td>
</tr>
</table>

## hc / stock-note.rejection-in

SSIM 0.6799

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.rejection-in.webp" width="480" alt="mock hc stock-note.rejection-in"></td>
<td><img src="app-captures/hc/stock-note.rejection-in.webp" width="480" alt="app hc stock-note.rejection-in"></td>
</tr>
</table>

## light / stock-journal.manufacture-unsupported

SSIM 0.6801

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.manufacture-unsupported.webp" width="480" alt="mock light stock-journal.manufacture-unsupported"></td>
<td><img src="app-captures/light/stock-journal.manufacture-unsupported.webp" width="480" alt="app light stock-journal.manufacture-unsupported"></td>
</tr>
</table>

## dark / security.level

SSIM 0.6805

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.level.webp" width="480" alt="mock dark security.level"></td>
<td><img src="app-captures/dark/security.level.webp" width="480" alt="app dark security.level"></td>
</tr>
</table>

## hc / tds.return

SSIM 0.6810

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.return.webp" width="480" alt="mock hc tds.return"></td>
<td><img src="app-captures/hc/tds.return.webp" width="480" alt="app hc tds.return"></td>
</tr>
</table>

## dark / gst.gstr1

SSIM 0.6811

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.gstr1.webp" width="480" alt="mock dark gst.gstr1"></td>
<td><img src="app-captures/dark/gst.gstr1.webp" width="480" alt="app dark gst.gstr1"></td>
</tr>
</table>

## light / payroll.pay-head-pt

SSIM 0.6813

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.pay-head-pt.webp" width="480" alt="mock light payroll.pay-head-pt"></td>
<td><img src="app-captures/light/payroll.pay-head-pt.webp" width="480" alt="app light payroll.pay-head-pt"></td>
</tr>
</table>

## light / balance-sheet.voucher

SSIM 0.6813

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher.webp" width="480" alt="mock light balance-sheet.voucher"></td>
<td><img src="app-captures/light/balance-sheet.voucher.webp" width="480" alt="app light balance-sheet.voucher"></td>
</tr>
</table>

## light / payment.cost-centres

SSIM 0.6814

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.cost-centres.webp" width="480" alt="mock light payment.cost-centres"></td>
<td><img src="app-captures/light/payment.cost-centres.webp" width="480" alt="app light payment.cost-centres"></td>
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

## light / profit-and-loss.auto-column

SSIM 0.6816

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.auto-column.webp" width="480" alt="mock light profit-and-loss.auto-column"></td>
<td><img src="app-captures/light/profit-and-loss.auto-column.webp" width="480" alt="app light profit-and-loss.auto-column"></td>
</tr>
</table>

## hc / stock-note.validation-error

SSIM 0.6818

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.validation-error.webp" width="480" alt="mock hc stock-note.validation-error"></td>
<td><img src="app-captures/hc/stock-note.validation-error.webp" width="480" alt="app hc stock-note.validation-error"></td>
</tr>
</table>

## dark / ca.sheet-stock-items

SSIM 0.6821

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ca.sheet-stock-items.webp" width="480" alt="mock dark ca.sheet-stock-items"></td>
<td><img src="app-captures/dark/ca.sheet-stock-items.webp" width="480" alt="app dark ca.sheet-stock-items"></td>
</tr>
</table>

## dark / sales-invoice.export

SSIM 0.6825

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.export.webp" width="480" alt="mock dark sales-invoice.export"></td>
<td><img src="app-captures/dark/sales-invoice.export.webp" width="480" alt="app dark sales-invoice.export"></td>
</tr>
</table>

## hc / payroll.multi-create-refused

SSIM 0.6825

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.multi-create-refused.webp" width="480" alt="mock hc payroll.multi-create-refused"></td>
<td><img src="app-captures/hc/payroll.multi-create-refused.webp" width="480" alt="app hc payroll.multi-create-refused"></td>
</tr>
</table>

## light / security.level

SSIM 0.6826

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.level.webp" width="480" alt="mock light security.level"></td>
<td><img src="app-captures/light/security.level.webp" width="480" alt="app light security.level"></td>
</tr>
</table>

## hc / payroll.pick-employee

SSIM 0.6827

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.pick-employee.webp" width="480" alt="mock hc payroll.pick-employee"></td>
<td><img src="app-captures/hc/payroll.pick-employee.webp" width="480" alt="app hc payroll.pick-employee"></td>
</tr>
</table>

## dark / payment.cost-centres

SSIM 0.6828

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payment.cost-centres.webp" width="480" alt="mock dark payment.cost-centres"></td>
<td><img src="app-captures/dark/payment.cost-centres.webp" width="480" alt="app dark payment.cost-centres"></td>
</tr>
</table>

## light / tds.return

SSIM 0.6828

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.return.webp" width="480" alt="mock light tds.return"></td>
<td><img src="app-captures/light/tds.return.webp" width="480" alt="app light tds.return"></td>
</tr>
</table>

## hc / stock-journal.batch

SSIM 0.6831

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.batch.webp" width="480" alt="mock hc stock-journal.batch"></td>
<td><img src="app-captures/hc/stock-journal.batch.webp" width="480" alt="app hc stock-journal.batch"></td>
</tr>
</table>

## hc / contra.alter-forex

SSIM 0.6833

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/contra.alter-forex.webp" width="480" alt="mock hc contra.alter-forex"></td>
<td><img src="app-captures/hc/contra.alter-forex.webp" width="480" alt="app hc contra.alter-forex"></td>
</tr>
</table>

## light / hi.gst.gstr1

SSIM 0.6835

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.gst.gstr1.webp" width="480" alt="mock light hi.gst.gstr1"></td>
<td><img src="app-captures/light/hi.gst.gstr1.webp" width="480" alt="app light hi.gst.gstr1"></td>
</tr>
</table>

## dark / stock-journal.manufacture

SSIM 0.6836

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.manufacture.webp" width="480" alt="mock dark stock-journal.manufacture"></td>
<td><img src="app-captures/dark/stock-journal.manufacture.webp" width="480" alt="app dark stock-journal.manufacture"></td>
</tr>
</table>

## light / company.refused

SSIM 0.6838

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/company.refused.webp" width="480" alt="mock light company.refused"></td>
<td><img src="app-captures/light/company.refused.webp" width="480" alt="app light company.refused"></td>
</tr>
</table>

## light / hi.home.default

SSIM 0.6839

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.home.default.webp" width="480" alt="mock light hi.home.default"></td>
<td><img src="app-captures/light/hi.home.default.webp" width="480" alt="app light hi.home.default"></td>
</tr>
</table>

## hc / payroll.settings-new

SSIM 0.6842

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.settings-new.webp" width="480" alt="mock hc payroll.settings-new"></td>
<td><img src="app-captures/hc/payroll.settings-new.webp" width="480" alt="app hc payroll.settings-new"></td>
</tr>
</table>

## light / balance-sheet.default

SSIM 0.6843

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.default.webp" width="480" alt="mock light balance-sheet.default"></td>
<td><img src="app-captures/light/balance-sheet.default.webp" width="480" alt="app light balance-sheet.default"></td>
</tr>
</table>

## light / stock-journal.alter-alloc-rate

SSIM 0.6845

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.alter-alloc-rate.webp" width="480" alt="mock light stock-journal.alter-alloc-rate"></td>
<td><img src="app-captures/light/stock-journal.alter-alloc-rate.webp" width="480" alt="app light stock-journal.alter-alloc-rate"></td>
</tr>
</table>

## light / stock-journal.alter-godowns

SSIM 0.6845

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.alter-godowns.webp" width="480" alt="mock light stock-journal.alter-godowns"></td>
<td><img src="app-captures/light/stock-journal.alter-godowns.webp" width="480" alt="app light stock-journal.alter-godowns"></td>
</tr>
</table>

## light / price-list.validation-error

SSIM 0.6846

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/price-list.validation-error.webp" width="480" alt="mock light price-list.validation-error"></td>
<td><img src="app-captures/light/price-list.validation-error.webp" width="480" alt="app light price-list.validation-error"></td>
</tr>
</table>

## hc / purchase.reverse-charge-no-date

SSIM 0.6846

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/purchase.reverse-charge-no-date.webp" width="480" alt="mock hc purchase.reverse-charge-no-date"></td>
<td><img src="app-captures/hc/purchase.reverse-charge-no-date.webp" width="480" alt="app hc purchase.reverse-charge-no-date"></td>
</tr>
</table>

## hc / payroll.settings

SSIM 0.6848

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.settings.webp" width="480" alt="mock hc payroll.settings"></td>
<td><img src="app-captures/hc/payroll.settings.webp" width="480" alt="app hc payroll.settings"></td>
</tr>
</table>

## hc / tds.role-specified

SSIM 0.6848

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.role-specified.webp" width="480" alt="mock hc tds.role-specified"></td>
<td><img src="app-captures/hc/tds.role-specified.webp" width="480" alt="app hc tds.role-specified"></td>
</tr>
</table>

## hc / payroll.employee-create

SSIM 0.6849

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.employee-create.webp" width="480" alt="mock hc payroll.employee-create"></td>
<td><img src="app-captures/hc/payroll.employee-create.webp" width="480" alt="app hc payroll.employee-create"></td>
</tr>
</table>

## hc / order.validation-error

SSIM 0.6851

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/order.validation-error.webp" width="480" alt="mock hc order.validation-error"></td>
<td><img src="app-captures/hc/order.validation-error.webp" width="480" alt="app hc order.validation-error"></td>
</tr>
</table>

## light / hi.balance-sheet.default

SSIM 0.6852

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.balance-sheet.default.webp" width="480" alt="mock light hi.balance-sheet.default"></td>
<td><img src="app-captures/light/hi.balance-sheet.default.webp" width="480" alt="app light hi.balance-sheet.default"></td>
</tr>
</table>

## light / tds.return-abroad

SSIM 0.6854

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.return-abroad.webp" width="480" alt="mock light tds.return-abroad"></td>
<td><img src="app-captures/light/tds.return-abroad.webp" width="480" alt="app light tds.return-abroad"></td>
</tr>
</table>

## dark / sales-invoice.export-service

SSIM 0.6858

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.export-service.webp" width="480" alt="mock dark sales-invoice.export-service"></td>
<td><img src="app-captures/dark/sales-invoice.export-service.webp" width="480" alt="app dark sales-invoice.export-service"></td>
</tr>
</table>

## light / receipt.default

SSIM 0.6858

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/receipt.default.webp" width="480" alt="mock light receipt.default"></td>
<td><img src="app-captures/light/receipt.default.webp" width="480" alt="app light receipt.default"></td>
</tr>
</table>

## hc / payroll.pay-slip

SSIM 0.6861

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.pay-slip.webp" width="480" alt="mock hc payroll.pay-slip"></td>
<td><img src="app-captures/hc/payroll.pay-slip.webp" width="480" alt="app hc payroll.pay-slip"></td>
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

## hc / sales-invoice.print-forex

SSIM 0.6865

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.print-forex.webp" width="480" alt="mock hc sales-invoice.print-forex"></td>
<td><img src="app-captures/hc/sales-invoice.print-forex.webp" width="480" alt="app hc sales-invoice.print-forex"></td>
</tr>
</table>

## dark / ca.sheet-all-companies

SSIM 0.6868

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ca.sheet-all-companies.webp" width="480" alt="mock dark ca.sheet-all-companies"></td>
<td><img src="app-captures/dark/ca.sheet-all-companies.webp" width="480" alt="app dark ca.sheet-all-companies"></td>
</tr>
</table>

## hc / gst-registrations.refused

SSIM 0.6870

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst-registrations.refused.webp" width="480" alt="mock hc gst-registrations.refused"></td>
<td><img src="app-captures/hc/gst-registrations.refused.webp" width="480" alt="app hc gst-registrations.refused"></td>
</tr>
</table>

## dark / godown-summary.detailed

SSIM 0.6870

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/godown-summary.detailed.webp" width="480" alt="mock dark godown-summary.detailed"></td>
<td><img src="app-captures/dark/godown-summary.detailed.webp" width="480" alt="app dark godown-summary.detailed"></td>
</tr>
</table>

## dark / stock-summary.provisional

SSIM 0.6870

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-summary.provisional.webp" width="480" alt="mock dark stock-summary.provisional"></td>
<td><img src="app-captures/dark/stock-summary.provisional.webp" width="480" alt="app dark stock-summary.provisional"></td>
</tr>
</table>

## dark / gst-registrations.recorded

SSIM 0.6871

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst-registrations.recorded.webp" width="480" alt="mock dark gst-registrations.recorded"></td>
<td><img src="app-captures/dark/gst-registrations.recorded.webp" width="480" alt="app dark gst-registrations.recorded"></td>
</tr>
</table>

## light / gst-registrations.recorded

SSIM 0.6871

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst-registrations.recorded.webp" width="480" alt="mock light gst-registrations.recorded"></td>
<td><img src="app-captures/light/gst-registrations.recorded.webp" width="480" alt="app light gst-registrations.recorded"></td>
</tr>
</table>

## light / profit-and-loss.default

SSIM 0.6871

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.default.webp" width="480" alt="mock light profit-and-loss.default"></td>
<td><img src="app-captures/light/profit-and-loss.default.webp" width="480" alt="app light profit-and-loss.default"></td>
</tr>
</table>

## hc / payroll.attendance-refused

SSIM 0.6871

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.attendance-refused.webp" width="480" alt="mock hc payroll.attendance-refused"></td>
<td><img src="app-captures/hc/payroll.attendance-refused.webp" width="480" alt="app hc payroll.attendance-refused"></td>
</tr>
</table>

## hc / gst.cmp08-no-category

SSIM 0.6871

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.cmp08-no-category.webp" width="480" alt="mock hc gst.cmp08-no-category"></td>
<td><img src="app-captures/hc/gst.cmp08-no-category.webp" width="480" alt="app hc gst.cmp08-no-category"></td>
</tr>
</table>

## light / payment.bill-wise

SSIM 0.6874

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.bill-wise.webp" width="480" alt="mock light payment.bill-wise"></td>
<td><img src="app-captures/light/payment.bill-wise.webp" width="480" alt="app light payment.bill-wise"></td>
</tr>
</table>

## light / home.adjust-rule

SSIM 0.6874

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.adjust-rule.webp" width="480" alt="mock light home.adjust-rule"></td>
<td><img src="app-captures/light/home.adjust-rule.webp" width="480" alt="app light home.adjust-rule"></td>
</tr>
</table>

## dark / ca.sheet-import

SSIM 0.6875

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ca.sheet-import.webp" width="480" alt="mock dark ca.sheet-import"></td>
<td><img src="app-captures/dark/ca.sheet-import.webp" width="480" alt="app dark ca.sheet-import"></td>
</tr>
</table>

## light / ai.quick-entry.accepted

SSIM 0.6875

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.quick-entry.accepted.webp" width="480" alt="mock light ai.quick-entry.accepted"></td>
<td><img src="app-captures/light/ai.quick-entry.accepted.webp" width="480" alt="app light ai.quick-entry.accepted"></td>
</tr>
</table>

## light / payroll.settings-view

SSIM 0.6875

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.settings-view.webp" width="480" alt="mock light payroll.settings-view"></td>
<td><img src="app-captures/light/payroll.settings-view.webp" width="480" alt="app light payroll.settings-view"></td>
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

## hc / tds.challans

SSIM 0.6876

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.challans.webp" width="480" alt="mock hc tds.challans"></td>
<td><img src="app-captures/hc/tds.challans.webp" width="480" alt="app hc tds.challans"></td>
</tr>
</table>

## light / party-docs.statement

SSIM 0.6879

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/party-docs.statement.webp" width="480" alt="mock light party-docs.statement"></td>
<td><img src="app-captures/light/party-docs.statement.webp" width="480" alt="app light party-docs.statement"></td>
</tr>
</table>

## hc / stock-note.order-nos

SSIM 0.6886

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.order-nos.webp" width="480" alt="mock hc stock-note.order-nos"></td>
<td><img src="app-captures/hc/stock-note.order-nos.webp" width="480" alt="app hc stock-note.order-nos"></td>
</tr>
</table>

## dark / hi.home.default

SSIM 0.6894

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.home.default.webp" width="480" alt="mock dark hi.home.default"></td>
<td><img src="app-captures/dark/hi.home.default.webp" width="480" alt="app dark hi.home.default"></td>
</tr>
</table>

## hc / journal.forex-class

SSIM 0.6895

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.forex-class.webp" width="480" alt="mock hc journal.forex-class"></td>
<td><img src="app-captures/hc/journal.forex-class.webp" width="480" alt="app hc journal.forex-class"></td>
</tr>
</table>

## light / home.auditor

SSIM 0.6896

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.auditor.webp" width="480" alt="mock light home.auditor"></td>
<td><img src="app-captures/light/home.auditor.webp" width="480" alt="app light home.auditor"></td>
</tr>
</table>

## light / company.details

SSIM 0.6898

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/company.details.webp" width="480" alt="mock light company.details"></td>
<td><img src="app-captures/light/company.details.webp" width="480" alt="app light company.details"></td>
</tr>
</table>

## light / ca.export

SSIM 0.6903

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ca.export.webp" width="480" alt="mock light ca.export"></td>
<td><img src="app-captures/light/ca.export.webp" width="480" alt="app light ca.export"></td>
</tr>
</table>

## dark / hi.gst.gstr1

SSIM 0.6904

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.gst.gstr1.webp" width="480" alt="mock dark hi.gst.gstr1"></td>
<td><img src="app-captures/dark/hi.gst.gstr1.webp" width="480" alt="app dark hi.gst.gstr1"></td>
</tr>
</table>

## dark / sales-invoice.b2c

SSIM 0.6905

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.b2c.webp" width="480" alt="mock dark sales-invoice.b2c"></td>
<td><img src="app-captures/dark/sales-invoice.b2c.webp" width="480" alt="app dark sales-invoice.b2c"></td>
</tr>
</table>

## dark / company.refused

SSIM 0.6906

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/company.refused.webp" width="480" alt="mock dark company.refused"></td>
<td><img src="app-captures/dark/company.refused.webp" width="480" alt="app dark company.refused"></td>
</tr>
</table>

## hc / stock-journal.multi-user

SSIM 0.6906

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.multi-user.webp" width="480" alt="mock hc stock-journal.multi-user"></td>
<td><img src="app-captures/hc/stock-journal.multi-user.webp" width="480" alt="app hc stock-journal.multi-user"></td>
</tr>
</table>

## light / stock-journal.alter-mfg-additional

SSIM 0.6906

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.alter-mfg-additional.webp" width="480" alt="mock light stock-journal.alter-mfg-additional"></td>
<td><img src="app-captures/light/stock-journal.alter-mfg-additional.webp" width="480" alt="app light stock-journal.alter-mfg-additional"></td>
</tr>
</table>

## hc / journal.validation-error

SSIM 0.6906

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.validation-error.webp" width="480" alt="mock hc journal.validation-error"></td>
<td><img src="app-captures/hc/journal.validation-error.webp" width="480" alt="app hc journal.validation-error"></td>
</tr>
</table>

## dark / payroll.pay-head-pt

SSIM 0.6906

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.pay-head-pt.webp" width="480" alt="mock dark payroll.pay-head-pt"></td>
<td><img src="app-captures/dark/payroll.pay-head-pt.webp" width="480" alt="app dark payroll.pay-head-pt"></td>
</tr>
</table>

## light / payment.overdraft

SSIM 0.6908

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.overdraft.webp" width="480" alt="mock light payment.overdraft"></td>
<td><img src="app-captures/light/payment.overdraft.webp" width="480" alt="app light payment.overdraft"></td>
</tr>
</table>

## light / company.changed

SSIM 0.6910

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/company.changed.webp" width="480" alt="mock light company.changed"></td>
<td><img src="app-captures/light/company.changed.webp" width="480" alt="app light company.changed"></td>
</tr>
</table>

## dark / home.auditor

SSIM 0.6913

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.auditor.webp" width="480" alt="mock dark home.auditor"></td>
<td><img src="app-captures/dark/home.auditor.webp" width="480" alt="app dark home.auditor"></td>
</tr>
</table>

## light / einvoice.settings

SSIM 0.6913

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/einvoice.settings.webp" width="480" alt="mock light einvoice.settings"></td>
<td><img src="app-captures/light/einvoice.settings.webp" width="480" alt="app light einvoice.settings"></td>
</tr>
</table>

## light / payment.alter-double-entry

SSIM 0.6913

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.alter-double-entry.webp" width="480" alt="mock light payment.alter-double-entry"></td>
<td><img src="app-captures/light/payment.alter-double-entry.webp" width="480" alt="app light payment.alter-double-entry"></td>
</tr>
</table>

## light / stock-journal.alter-mfg

SSIM 0.6913

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.alter-mfg.webp" width="480" alt="mock light stock-journal.alter-mfg"></td>
<td><img src="app-captures/light/stock-journal.alter-mfg.webp" width="480" alt="app light stock-journal.alter-mfg"></td>
</tr>
</table>

## dark / sales-invoice.print-forex

SSIM 0.6917

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.print-forex.webp" width="480" alt="mock dark sales-invoice.print-forex"></td>
<td><img src="app-captures/dark/sales-invoice.print-forex.webp" width="480" alt="app dark sales-invoice.print-forex"></td>
</tr>
</table>

## dark / tds.return-abroad

SSIM 0.6918

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.return-abroad.webp" width="480" alt="mock dark tds.return-abroad"></td>
<td><img src="app-captures/dark/tds.return-abroad.webp" width="480" alt="app dark tds.return-abroad"></td>
</tr>
</table>

## hc / currencies.default

SSIM 0.6921

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/currencies.default.webp" width="480" alt="mock hc currencies.default"></td>
<td><img src="app-captures/hc/currencies.default.webp" width="480" alt="app hc currencies.default"></td>
</tr>
</table>

## hc / stock-journal.default

SSIM 0.6921

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-journal.default.webp" width="480" alt="mock hc stock-journal.default"></td>
<td><img src="app-captures/hc/stock-journal.default.webp" width="480" alt="app hc stock-journal.default"></td>
</tr>
</table>

## hc / sales-invoice.no-gst

SSIM 0.6925

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.no-gst.webp" width="480" alt="mock hc sales-invoice.no-gst"></td>
<td><img src="app-captures/hc/sales-invoice.no-gst.webp" width="480" alt="app hc sales-invoice.no-gst"></td>
</tr>
</table>

## light / profit-and-loss.print-saved

SSIM 0.6928

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.print-saved.webp" width="480" alt="mock light profit-and-loss.print-saved"></td>
<td><img src="app-captures/light/profit-and-loss.print-saved.webp" width="480" alt="app light profit-and-loss.print-saved"></td>
</tr>
</table>

## hc / journal.discard-ask

SSIM 0.6929

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.discard-ask.webp" width="480" alt="mock hc journal.discard-ask"></td>
<td><img src="app-captures/hc/journal.discard-ask.webp" width="480" alt="app hc journal.discard-ask"></td>
</tr>
</table>

## light / stock-journal.transfer

SSIM 0.6931

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.transfer.webp" width="480" alt="mock light stock-journal.transfer"></td>
<td><img src="app-captures/light/stock-journal.transfer.webp" width="480" alt="app light stock-journal.transfer"></td>
</tr>
</table>

## dark / profit-and-loss.auto-column

SSIM 0.6932

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.auto-column.webp" width="480" alt="mock dark profit-and-loss.auto-column"></td>
<td><img src="app-captures/dark/profit-and-loss.auto-column.webp" width="480" alt="app dark profit-and-loss.auto-column"></td>
</tr>
</table>

## hc / balance-sheet.voucher-preclosed

SSIM 0.6937

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.voucher-preclosed.webp" width="480" alt="mock hc balance-sheet.voucher-preclosed"></td>
<td><img src="app-captures/hc/balance-sheet.voucher-preclosed.webp" width="480" alt="app hc balance-sheet.voucher-preclosed"></td>
</tr>
</table>

## hc / palette.commands

SSIM 0.6938

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/palette.commands.webp" width="480" alt="mock hc palette.commands"></td>
<td><img src="app-captures/hc/palette.commands.webp" width="480" alt="app hc palette.commands"></td>
</tr>
</table>

## hc / payroll.process

SSIM 0.6943

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.process.webp" width="480" alt="mock hc payroll.process"></td>
<td><img src="app-captures/hc/payroll.process.webp" width="480" alt="app hc payroll.process"></td>
</tr>
</table>

## hc / gst.recon-reverse-charge

SSIM 0.6945

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.recon-reverse-charge.webp" width="480" alt="mock hc gst.recon-reverse-charge"></td>
<td><img src="app-captures/hc/gst.recon-reverse-charge.webp" width="480" alt="app hc gst.recon-reverse-charge"></td>
</tr>
</table>

## dark / ca.export

SSIM 0.6945

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ca.export.webp" width="480" alt="mock dark ca.export"></td>
<td><img src="app-captures/dark/ca.export.webp" width="480" alt="app dark ca.export"></td>
</tr>
</table>

## dark / stock-journal.manufacture-unsupported

SSIM 0.6946

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.manufacture-unsupported.webp" width="480" alt="mock dark stock-journal.manufacture-unsupported"></td>
<td><img src="app-captures/dark/stock-journal.manufacture-unsupported.webp" width="480" alt="app dark stock-journal.manufacture-unsupported"></td>
</tr>
</table>

## hc / credit-note.default

SSIM 0.6946

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/credit-note.default.webp" width="480" alt="mock hc credit-note.default"></td>
<td><img src="app-captures/hc/credit-note.default.webp" width="480" alt="app hc credit-note.default"></td>
</tr>
</table>

## light / sales-invoice.saved

SSIM 0.6947

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.saved.webp" width="480" alt="mock light sales-invoice.saved"></td>
<td><img src="app-captures/light/sales-invoice.saved.webp" width="480" alt="app light sales-invoice.saved"></td>
</tr>
</table>

## dark / price-list.validation-error

SSIM 0.6947

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/price-list.validation-error.webp" width="480" alt="mock dark price-list.validation-error"></td>
<td><img src="app-captures/dark/price-list.validation-error.webp" width="480" alt="app dark price-list.validation-error"></td>
</tr>
</table>

## light / stock-journal.alter

SSIM 0.6949

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.alter.webp" width="480" alt="mock light stock-journal.alter"></td>
<td><img src="app-captures/light/stock-journal.alter.webp" width="480" alt="app light stock-journal.alter"></td>
</tr>
</table>

## hc / payment.default

SSIM 0.6956

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payment.default.webp" width="480" alt="mock hc payment.default"></td>
<td><img src="app-captures/hc/payment.default.webp" width="480" alt="app hc payment.default"></td>
</tr>
</table>

## dark / masters.no-match

SSIM 0.6959

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.no-match.webp" width="480" alt="mock dark masters.no-match"></td>
<td><img src="app-captures/dark/masters.no-match.webp" width="480" alt="app dark masters.no-match"></td>
</tr>
</table>

## hc / ai.purchase-bill.cloud-send

SSIM 0.6959

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.purchase-bill.cloud-send.webp" width="480" alt="mock hc ai.purchase-bill.cloud-send"></td>
<td><img src="app-captures/hc/ai.purchase-bill.cloud-send.webp" width="480" alt="app hc ai.purchase-bill.cloud-send"></td>
</tr>
</table>

## light / day-book.print-preview

SSIM 0.6960

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/day-book.print-preview.webp" width="480" alt="mock light day-book.print-preview"></td>
<td><img src="app-captures/light/day-book.print-preview.webp" width="480" alt="app light day-book.print-preview"></td>
</tr>
</table>

## dark / party-docs.statement

SSIM 0.6962

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/party-docs.statement.webp" width="480" alt="mock dark party-docs.statement"></td>
<td><img src="app-captures/dark/party-docs.statement.webp" width="480" alt="app dark party-docs.statement"></td>
</tr>
</table>

## hc / import.wizard-reconcile

SSIM 0.6966

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.wizard-reconcile.webp" width="480" alt="mock hc import.wizard-reconcile"></td>
<td><img src="app-captures/hc/import.wizard-reconcile.webp" width="480" alt="app hc import.wizard-reconcile"></td>
</tr>
</table>

## light / stock-summary.default

SSIM 0.6968

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-summary.default.webp" width="480" alt="mock light stock-summary.default"></td>
<td><img src="app-captures/light/stock-summary.default.webp" width="480" alt="app light stock-summary.default"></td>
</tr>
</table>

## hc / day-book.cancelled

SSIM 0.6970

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/day-book.cancelled.webp" width="480" alt="mock hc day-book.cancelled"></td>
<td><img src="app-captures/hc/day-book.cancelled.webp" width="480" alt="app hc day-book.cancelled"></td>
</tr>
</table>

## light / bom.validation-error

SSIM 0.6973

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bom.validation-error.webp" width="480" alt="mock light bom.validation-error"></td>
<td><img src="app-captures/light/bom.validation-error.webp" width="480" alt="app light bom.validation-error"></td>
</tr>
</table>

## light / balance-sheet.loading

SSIM 0.6976

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.loading.webp" width="480" alt="mock light balance-sheet.loading"></td>
<td><img src="app-captures/light/balance-sheet.loading.webp" width="480" alt="app light balance-sheet.loading"></td>
</tr>
</table>

## light / stock-journal.production

SSIM 0.6979

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.production.webp" width="480" alt="mock light stock-journal.production"></td>
<td><img src="app-captures/light/stock-journal.production.webp" width="480" alt="app light stock-journal.production"></td>
</tr>
</table>

## dark / ca.sheet-delete-template

SSIM 0.6986

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/ca.sheet-delete-template.webp" width="480" alt="mock dark ca.sheet-delete-template"></td>
<td><img src="app-captures/dark/ca.sheet-delete-template.webp" width="480" alt="app dark ca.sheet-delete-template"></td>
</tr>
</table>

## dark / company.details

SSIM 0.6989

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/company.details.webp" width="480" alt="mock dark company.details"></td>
<td><img src="app-captures/dark/company.details.webp" width="480" alt="app dark company.details"></td>
</tr>
</table>

## hc / journal.number-taken

SSIM 0.6993

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.number-taken.webp" width="480" alt="mock hc journal.number-taken"></td>
<td><img src="app-captures/hc/journal.number-taken.webp" width="480" alt="app hc journal.number-taken"></td>
</tr>
</table>

## dark / payment.overdraft

SSIM 0.6995

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payment.overdraft.webp" width="480" alt="mock dark payment.overdraft"></td>
<td><img src="app-captures/dark/payment.overdraft.webp" width="480" alt="app dark payment.overdraft"></td>
</tr>
</table>

## dark / company.changed

SSIM 0.6997

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/company.changed.webp" width="480" alt="mock dark company.changed"></td>
<td><img src="app-captures/dark/company.changed.webp" width="480" alt="app dark company.changed"></td>
</tr>
</table>

## light / balance-sheet.voucher-audit-loading

SSIM 0.7002

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-audit-loading.webp" width="480" alt="mock light balance-sheet.voucher-audit-loading"></td>
<td><img src="app-captures/light/balance-sheet.voucher-audit-loading.webp" width="480" alt="app light balance-sheet.voucher-audit-loading"></td>
</tr>
</table>

## dark / profit-and-loss.print-saved

SSIM 0.7003

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.print-saved.webp" width="480" alt="mock dark profit-and-loss.print-saved"></td>
<td><img src="app-captures/dark/profit-and-loss.print-saved.webp" width="480" alt="app dark profit-and-loss.print-saved"></td>
</tr>
</table>

## dark / receipt.default

SSIM 0.7009

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/receipt.default.webp" width="480" alt="mock dark receipt.default"></td>
<td><img src="app-captures/dark/receipt.default.webp" width="480" alt="app dark receipt.default"></td>
</tr>
</table>

## hc / purchase.reverse-charge-f12-no

SSIM 0.7011

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/purchase.reverse-charge-f12-no.webp" width="480" alt="mock hc purchase.reverse-charge-f12-no"></td>
<td><img src="app-captures/hc/purchase.reverse-charge-f12-no.webp" width="480" alt="app hc purchase.reverse-charge-f12-no"></td>
</tr>
</table>

## hc / stock-note.receipt-note

SSIM 0.7011

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.receipt-note.webp" width="480" alt="mock hc stock-note.receipt-note"></td>
<td><img src="app-captures/hc/stock-note.receipt-note.webp" width="480" alt="app hc stock-note.receipt-note"></td>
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

## hc / sales-invoice.create-item

SSIM 0.7014

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/sales-invoice.create-item.webp" width="480" alt="mock hc sales-invoice.create-item"></td>
<td><img src="app-captures/hc/sales-invoice.create-item.webp" width="480" alt="app hc sales-invoice.create-item"></td>
</tr>
</table>

## light / stock-journal.validation-error

SSIM 0.7016

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.validation-error.webp" width="480" alt="mock light stock-journal.validation-error"></td>
<td><img src="app-captures/light/stock-journal.validation-error.webp" width="480" alt="app light stock-journal.validation-error"></td>
</tr>
</table>

## light / ca.sheet-delete-template

SSIM 0.7018

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ca.sheet-delete-template.webp" width="480" alt="mock light ca.sheet-delete-template"></td>
<td><img src="app-captures/light/ca.sheet-delete-template.webp" width="480" alt="app light ca.sheet-delete-template"></td>
</tr>
</table>

## dark / payroll.pay-head-computed

SSIM 0.7018

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.pay-head-computed.webp" width="480" alt="mock dark payroll.pay-head-computed"></td>
<td><img src="app-captures/dark/payroll.pay-head-computed.webp" width="480" alt="app dark payroll.pay-head-computed"></td>
</tr>
</table>

## hc / payroll.attendance-voucher

SSIM 0.7018

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.attendance-voucher.webp" width="480" alt="mock hc payroll.attendance-voucher"></td>
<td><img src="app-captures/hc/payroll.attendance-voucher.webp" width="480" alt="app hc payroll.attendance-voucher"></td>
</tr>
</table>

## dark / einvoice.settings

SSIM 0.7018

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/einvoice.settings.webp" width="480" alt="mock dark einvoice.settings"></td>
<td><img src="app-captures/dark/einvoice.settings.webp" width="480" alt="app dark einvoice.settings"></td>
</tr>
</table>

## dark / payment.alter-double-entry

SSIM 0.7020

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payment.alter-double-entry.webp" width="480" alt="mock dark payment.alter-double-entry"></td>
<td><img src="app-captures/dark/payment.alter-double-entry.webp" width="480" alt="app dark payment.alter-double-entry"></td>
</tr>
</table>

## hc / stock-note.multi-user

SSIM 0.7021

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.multi-user.webp" width="480" alt="mock hc stock-note.multi-user"></td>
<td><img src="app-captures/hc/stock-note.multi-user.webp" width="480" alt="app hc stock-note.multi-user"></td>
</tr>
</table>

## light / payroll.pay-head-computed

SSIM 0.7023

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.pay-head-computed.webp" width="480" alt="mock light payroll.pay-head-computed"></td>
<td><img src="app-captures/light/payroll.pay-head-computed.webp" width="480" alt="app light payroll.pay-head-computed"></td>
</tr>
</table>

## dark / home.adjust-rule

SSIM 0.7024

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.adjust-rule.webp" width="480" alt="mock dark home.adjust-rule"></td>
<td><img src="app-captures/dark/home.adjust-rule.webp" width="480" alt="app dark home.adjust-rule"></td>
</tr>
</table>

## hc / debit-note.default

SSIM 0.7024

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/debit-note.default.webp" width="480" alt="mock hc debit-note.default"></td>
<td><img src="app-captures/hc/debit-note.default.webp" width="480" alt="app hc debit-note.default"></td>
</tr>
</table>

## hc / security.encrypted

SSIM 0.7024

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.encrypted.webp" width="480" alt="mock hc security.encrypted"></td>
<td><img src="app-captures/hc/security.encrypted.webp" width="480" alt="app hc security.encrypted"></td>
</tr>
</table>

## light / masters.no-match

SSIM 0.7025

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.no-match.webp" width="480" alt="mock light masters.no-match"></td>
<td><img src="app-captures/light/masters.no-match.webp" width="480" alt="app light masters.no-match"></td>
</tr>
</table>

## light / masters.item-standard-price

SSIM 0.7026

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.item-standard-price.webp" width="480" alt="mock light masters.item-standard-price"></td>
<td><img src="app-captures/light/masters.item-standard-price.webp" width="480" alt="app light masters.item-standard-price"></td>
</tr>
</table>

## dark / payment.bill-wise

SSIM 0.7026

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payment.bill-wise.webp" width="480" alt="mock dark payment.bill-wise"></td>
<td><img src="app-captures/dark/payment.bill-wise.webp" width="480" alt="app dark payment.bill-wise"></td>
</tr>
</table>

## hc / order.purchase-order

SSIM 0.7026

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/order.purchase-order.webp" width="480" alt="mock hc order.purchase-order"></td>
<td><img src="app-captures/hc/order.purchase-order.webp" width="480" alt="app hc order.purchase-order"></td>
</tr>
</table>

## light / cash-flow.default

SSIM 0.7029

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cash-flow.default.webp" width="480" alt="mock light cash-flow.default"></td>
<td><img src="app-captures/light/cash-flow.default.webp" width="480" alt="app light cash-flow.default"></td>
</tr>
</table>

## dark / profit-and-loss.default

SSIM 0.7032

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.default.webp" width="480" alt="mock dark profit-and-loss.default"></td>
<td><img src="app-captures/dark/profit-and-loss.default.webp" width="480" alt="app dark profit-and-loss.default"></td>
</tr>
</table>

## dark / masters.item-standard-price

SSIM 0.7034

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.item-standard-price.webp" width="480" alt="mock dark masters.item-standard-price"></td>
<td><img src="app-captures/dark/masters.item-standard-price.webp" width="480" alt="app dark masters.item-standard-price"></td>
</tr>
</table>

## light / purchase.reverse-charge-item

SSIM 0.7036

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/purchase.reverse-charge-item.webp" width="480" alt="mock light purchase.reverse-charge-item"></td>
<td><img src="app-captures/light/purchase.reverse-charge-item.webp" width="480" alt="app light purchase.reverse-charge-item"></td>
</tr>
</table>

## hc / stock-note.delivery-note

SSIM 0.7036

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.delivery-note.webp" width="480" alt="mock hc stock-note.delivery-note"></td>
<td><img src="app-captures/hc/stock-note.delivery-note.webp" width="480" alt="app hc stock-note.delivery-note"></td>
</tr>
</table>

## hc / ai.ask.unsupported

SSIM 0.7037

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.ask.unsupported.webp" width="480" alt="mock hc ai.ask.unsupported"></td>
<td><img src="app-captures/hc/ai.ask.unsupported.webp" width="480" alt="app hc ai.ask.unsupported"></td>
</tr>
</table>

## dark / payroll.settings-view

SSIM 0.7038

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.settings-view.webp" width="480" alt="mock dark payroll.settings-view"></td>
<td><img src="app-captures/dark/payroll.settings-view.webp" width="480" alt="app dark payroll.settings-view"></td>
</tr>
</table>

## hc / gst.cmp08

SSIM 0.7038

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.cmp08.webp" width="480" alt="mock hc gst.cmp08"></td>
<td><img src="app-captures/hc/gst.cmp08.webp" width="480" alt="app hc gst.cmp08"></td>
</tr>
</table>

## hc / order.sales-order

SSIM 0.7038

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/order.sales-order.webp" width="480" alt="mock hc order.sales-order"></td>
<td><img src="app-captures/hc/order.sales-order.webp" width="480" alt="app hc order.sales-order"></td>
</tr>
</table>

## hc / stock-note.rejection-out

SSIM 0.7039

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.rejection-out.webp" width="480" alt="mock hc stock-note.rejection-out"></td>
<td><img src="app-captures/hc/stock-note.rejection-out.webp" width="480" alt="app hc stock-note.rejection-out"></td>
</tr>
</table>

## dark / stock-summary.default

SSIM 0.7041

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-summary.default.webp" width="480" alt="mock dark stock-summary.default"></td>
<td><img src="app-captures/dark/stock-summary.default.webp" width="480" alt="app dark stock-summary.default"></td>
</tr>
</table>

## dark / tds.role-specified

SSIM 0.7043

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.role-specified.webp" width="480" alt="mock dark tds.role-specified"></td>
<td><img src="app-captures/dark/tds.role-specified.webp" width="480" alt="app dark tds.role-specified"></td>
</tr>
</table>

## hc / order.alter

SSIM 0.7043

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/order.alter.webp" width="480" alt="mock hc order.alter"></td>
<td><img src="app-captures/hc/order.alter.webp" width="480" alt="app hc order.alter"></td>
</tr>
</table>

## light / trial-balance.loading

SSIM 0.7046

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/trial-balance.loading.webp" width="480" alt="mock light trial-balance.loading"></td>
<td><img src="app-captures/light/trial-balance.loading.webp" width="480" alt="app light trial-balance.loading"></td>
</tr>
</table>

## hc / journal.save-ask

SSIM 0.7047

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.save-ask.webp" width="480" alt="mock hc journal.save-ask"></td>
<td><img src="app-captures/hc/journal.save-ask.webp" width="480" alt="app hc journal.save-ask"></td>
</tr>
</table>

## hc / payroll.group-multi-create

SSIM 0.7049

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.group-multi-create.webp" width="480" alt="mock hc payroll.group-multi-create"></td>
<td><img src="app-captures/hc/payroll.group-multi-create.webp" width="480" alt="app hc payroll.group-multi-create"></td>
</tr>
</table>

## dark / stock-journal.alter-mfg-additional

SSIM 0.7050

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.alter-mfg-additional.webp" width="480" alt="mock dark stock-journal.alter-mfg-additional"></td>
<td><img src="app-captures/dark/stock-journal.alter-mfg-additional.webp" width="480" alt="app dark stock-journal.alter-mfg-additional"></td>
</tr>
</table>

## hc / stock-note.alter

SSIM 0.7052

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.alter.webp" width="480" alt="mock hc stock-note.alter"></td>
<td><img src="app-captures/hc/stock-note.alter.webp" width="480" alt="app hc stock-note.alter"></td>
</tr>
</table>

## dark / stock-journal.alter-alloc-rate

SSIM 0.7054

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.alter-alloc-rate.webp" width="480" alt="mock dark stock-journal.alter-alloc-rate"></td>
<td><img src="app-captures/dark/stock-journal.alter-alloc-rate.webp" width="480" alt="app dark stock-journal.alter-alloc-rate"></td>
</tr>
</table>

## dark / stock-journal.alter-godowns

SSIM 0.7055

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.alter-godowns.webp" width="480" alt="mock dark stock-journal.alter-godowns"></td>
<td><img src="app-captures/dark/stock-journal.alter-godowns.webp" width="480" alt="app dark stock-journal.alter-godowns"></td>
</tr>
</table>

## light / sales-invoice.print-forex

SSIM 0.7063

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.print-forex.webp" width="480" alt="mock light sales-invoice.print-forex"></td>
<td><img src="app-captures/light/sales-invoice.print-forex.webp" width="480" alt="app light sales-invoice.print-forex"></td>
</tr>
</table>

## light / purchase.validation-error

SSIM 0.7065

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/purchase.validation-error.webp" width="480" alt="mock light purchase.validation-error"></td>
<td><img src="app-captures/light/purchase.validation-error.webp" width="480" alt="app light purchase.validation-error"></td>
</tr>
</table>

## light / voucher-type-pick.other

SSIM 0.7065

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/voucher-type-pick.other.webp" width="480" alt="mock light voucher-type-pick.other"></td>
<td><img src="app-captures/light/voucher-type-pick.other.webp" width="480" alt="app light voucher-type-pick.other"></td>
</tr>
</table>

## dark / bom.validation-error

SSIM 0.7066

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bom.validation-error.webp" width="480" alt="mock dark bom.validation-error"></td>
<td><img src="app-captures/dark/bom.validation-error.webp" width="480" alt="app dark bom.validation-error"></td>
</tr>
</table>

## light / stock-journal.batch

SSIM 0.7069

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.batch.webp" width="480" alt="mock light stock-journal.batch"></td>
<td><img src="app-captures/light/stock-journal.batch.webp" width="480" alt="app light stock-journal.batch"></td>
</tr>
</table>

## hc / balance-sheet.group

SSIM 0.7069

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.group.webp" width="480" alt="mock hc balance-sheet.group"></td>
<td><img src="app-captures/hc/balance-sheet.group.webp" width="480" alt="app hc balance-sheet.group"></td>
</tr>
</table>

## light / payroll.settings

SSIM 0.7069

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.settings.webp" width="480" alt="mock light payroll.settings"></td>
<td><img src="app-captures/light/payroll.settings.webp" width="480" alt="app light payroll.settings"></td>
</tr>
</table>

## light / funds-flow.default

SSIM 0.7070

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/funds-flow.default.webp" width="480" alt="mock light funds-flow.default"></td>
<td><img src="app-captures/light/funds-flow.default.webp" width="480" alt="app light funds-flow.default"></td>
</tr>
</table>

## light / profit-and-loss.loading

SSIM 0.7071

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.loading.webp" width="480" alt="mock light profit-and-loss.loading"></td>
<td><img src="app-captures/light/profit-and-loss.loading.webp" width="480" alt="app light profit-and-loss.loading"></td>
</tr>
</table>

## hc / payroll.employee-refused

SSIM 0.7077

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.employee-refused.webp" width="480" alt="mock hc payroll.employee-refused"></td>
<td><img src="app-captures/hc/payroll.employee-refused.webp" width="480" alt="app hc payroll.employee-refused"></td>
</tr>
</table>

## dark / sales-invoice.saved

SSIM 0.7088

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.saved.webp" width="480" alt="mock dark sales-invoice.saved"></td>
<td><img src="app-captures/dark/sales-invoice.saved.webp" width="480" alt="app dark sales-invoice.saved"></td>
</tr>
</table>

## light / palette.voucher

SSIM 0.7091

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/palette.voucher.webp" width="480" alt="mock light palette.voucher"></td>
<td><img src="app-captures/light/palette.voucher.webp" width="480" alt="app light palette.voucher"></td>
</tr>
</table>

## hc / security.users

SSIM 0.7093

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.users.webp" width="480" alt="mock hc security.users"></td>
<td><img src="app-captures/hc/security.users.webp" width="480" alt="app hc security.users"></td>
</tr>
</table>

## hc / ai.home.loading-unnamed

SSIM 0.7096

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.home.loading-unnamed.webp" width="480" alt="mock hc ai.home.loading-unnamed"></td>
<td><img src="app-captures/hc/ai.home.loading-unnamed.webp" width="480" alt="app hc ai.home.loading-unnamed"></td>
</tr>
</table>

## dark / payroll.settings

SSIM 0.7098

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.settings.webp" width="480" alt="mock dark payroll.settings"></td>
<td><img src="app-captures/dark/payroll.settings.webp" width="480" alt="app dark payroll.settings"></td>
</tr>
</table>

## dark / purchase.validation-error

SSIM 0.7100

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/purchase.validation-error.webp" width="480" alt="mock dark purchase.validation-error"></td>
<td><img src="app-captures/dark/purchase.validation-error.webp" width="480" alt="app dark purchase.validation-error"></td>
</tr>
</table>

## hc / gst.recon

SSIM 0.7103

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.recon.webp" width="480" alt="mock hc gst.recon"></td>
<td><img src="app-captures/hc/gst.recon.webp" width="480" alt="app hc gst.recon"></td>
</tr>
</table>

## light / palette.search

SSIM 0.7104

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/palette.search.webp" width="480" alt="mock light palette.search"></td>
<td><img src="app-captures/light/palette.search.webp" width="480" alt="app light palette.search"></td>
</tr>
</table>

## light / payment.gstin-choose

SSIM 0.7108

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.gstin-choose.webp" width="480" alt="mock light payment.gstin-choose"></td>
<td><img src="app-captures/light/payment.gstin-choose.webp" width="480" alt="app light payment.gstin-choose"></td>
</tr>
</table>

## light / outstanding.payables

SSIM 0.7109

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/outstanding.payables.webp" width="480" alt="mock light outstanding.payables"></td>
<td><img src="app-captures/light/outstanding.payables.webp" width="480" alt="app light outstanding.payables"></td>
</tr>
</table>

## light / purchase.default

SSIM 0.7110

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/purchase.default.webp" width="480" alt="mock light purchase.default"></td>
<td><img src="app-captures/light/purchase.default.webp" width="480" alt="app light purchase.default"></td>
</tr>
</table>

## dark / stock-journal.alter

SSIM 0.7112

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.alter.webp" width="480" alt="mock dark stock-journal.alter"></td>
<td><img src="app-captures/dark/stock-journal.alter.webp" width="480" alt="app dark stock-journal.alter"></td>
</tr>
</table>

## light / payroll.employee-multi-create

SSIM 0.7113

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.employee-multi-create.webp" width="480" alt="mock light payroll.employee-multi-create"></td>
<td><img src="app-captures/light/payroll.employee-multi-create.webp" width="480" alt="app light payroll.employee-multi-create"></td>
</tr>
</table>

## light / balance-sheet.ledger-monthly

SSIM 0.7114

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.ledger-monthly.webp" width="480" alt="mock light balance-sheet.ledger-monthly"></td>
<td><img src="app-captures/light/balance-sheet.ledger-monthly.webp" width="480" alt="app light balance-sheet.ledger-monthly"></td>
</tr>
</table>

## hc / currencies.alter

SSIM 0.7117

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/currencies.alter.webp" width="480" alt="mock hc currencies.alter"></td>
<td><img src="app-captures/hc/currencies.alter.webp" width="480" alt="app hc currencies.alter"></td>
</tr>
</table>

## dark / outstanding.payables

SSIM 0.7117

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/outstanding.payables.webp" width="480" alt="mock dark outstanding.payables"></td>
<td><img src="app-captures/dark/outstanding.payables.webp" width="480" alt="app dark outstanding.payables"></td>
</tr>
</table>

## light / balance-sheet.group-monthly

SSIM 0.7117

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.group-monthly.webp" width="480" alt="mock light balance-sheet.group-monthly"></td>
<td><img src="app-captures/light/balance-sheet.group-monthly.webp" width="480" alt="app light balance-sheet.group-monthly"></td>
</tr>
</table>

## dark / stock-journal.alter-mfg

SSIM 0.7122

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.alter-mfg.webp" width="480" alt="mock dark stock-journal.alter-mfg"></td>
<td><img src="app-captures/dark/stock-journal.alter-mfg.webp" width="480" alt="app dark stock-journal.alter-mfg"></td>
</tr>
</table>

## dark / payroll.employee-multi-create

SSIM 0.7123

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.employee-multi-create.webp" width="480" alt="mock dark payroll.employee-multi-create"></td>
<td><img src="app-captures/dark/payroll.employee-multi-create.webp" width="480" alt="app dark payroll.employee-multi-create"></td>
</tr>
</table>

## hc / currencies.rates

SSIM 0.7124

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/currencies.rates.webp" width="480" alt="mock hc currencies.rates"></td>
<td><img src="app-captures/hc/currencies.rates.webp" width="480" alt="app hc currencies.rates"></td>
</tr>
</table>

## light / journal.alter-tds

SSIM 0.7124

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.alter-tds.webp" width="480" alt="mock light journal.alter-tds"></td>
<td><img src="app-captures/light/journal.alter-tds.webp" width="480" alt="app light journal.alter-tds"></td>
</tr>
</table>

## hc / payroll.voucher-alter

SSIM 0.7125

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.voucher-alter.webp" width="480" alt="mock hc payroll.voucher-alter"></td>
<td><img src="app-captures/hc/payroll.voucher-alter.webp" width="480" alt="app hc payroll.voucher-alter"></td>
</tr>
</table>

## hc / contra.forex

SSIM 0.7131

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/contra.forex.webp" width="480" alt="mock hc contra.forex"></td>
<td><img src="app-captures/hc/contra.forex.webp" width="480" alt="app hc contra.forex"></td>
</tr>
</table>

## hc / payroll.master-in-use

SSIM 0.7135

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.master-in-use.webp" width="480" alt="mock hc payroll.master-in-use"></td>
<td><img src="app-captures/hc/payroll.master-in-use.webp" width="480" alt="app hc payroll.master-in-use"></td>
</tr>
</table>

## dark / stock-journal.transfer

SSIM 0.7141

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.transfer.webp" width="480" alt="mock dark stock-journal.transfer"></td>
<td><img src="app-captures/dark/stock-journal.transfer.webp" width="480" alt="app dark stock-journal.transfer"></td>
</tr>
</table>

## dark / tds.payment

SSIM 0.7143

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.payment.webp" width="480" alt="mock dark tds.payment"></td>
<td><img src="app-captures/dark/tds.payment.webp" width="480" alt="app dark tds.payment"></td>
</tr>
</table>

## light / palette.no-results

SSIM 0.7147

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/palette.no-results.webp" width="480" alt="mock light palette.no-results"></td>
<td><img src="app-captures/light/palette.no-results.webp" width="480" alt="app light palette.no-results"></td>
</tr>
</table>

## dark / purchase.reverse-charge-item

SSIM 0.7150

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/purchase.reverse-charge-item.webp" width="480" alt="mock dark purchase.reverse-charge-item"></td>
<td><img src="app-captures/dark/purchase.reverse-charge-item.webp" width="480" alt="app dark purchase.reverse-charge-item"></td>
</tr>
</table>

## dark / stock-journal.production

SSIM 0.7150

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.production.webp" width="480" alt="mock dark stock-journal.production"></td>
<td><img src="app-captures/dark/stock-journal.production.webp" width="480" alt="app dark stock-journal.production"></td>
</tr>
</table>

## hc / payroll.employee-list

SSIM 0.7151

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.employee-list.webp" width="480" alt="mock hc payroll.employee-list"></td>
<td><img src="app-captures/hc/payroll.employee-list.webp" width="480" alt="app hc payroll.employee-list"></td>
</tr>
</table>

## dark / balance-sheet.ledger-monthly

SSIM 0.7151

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-monthly.webp" width="480" alt="mock dark balance-sheet.ledger-monthly"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-monthly.webp" width="480" alt="app dark balance-sheet.ledger-monthly"></td>
</tr>
</table>

## light / balance-sheet.ledger-monthly-auto-column

SSIM 0.7155

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.ledger-monthly-auto-column.webp" width="480" alt="mock light balance-sheet.ledger-monthly-auto-column"></td>
<td><img src="app-captures/light/balance-sheet.ledger-monthly-auto-column.webp" width="480" alt="app light balance-sheet.ledger-monthly-auto-column"></td>
</tr>
</table>

## light / stock-summary.loading

SSIM 0.7157

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-summary.loading.webp" width="480" alt="mock light stock-summary.loading"></td>
<td><img src="app-captures/light/stock-summary.loading.webp" width="480" alt="app light stock-summary.loading"></td>
</tr>
</table>

## light / price-list.default

SSIM 0.7158

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/price-list.default.webp" width="480" alt="mock light price-list.default"></td>
<td><img src="app-captures/light/price-list.default.webp" width="480" alt="app light price-list.default"></td>
</tr>
</table>

## dark / stock-journal.validation-error

SSIM 0.7159

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.validation-error.webp" width="480" alt="mock dark stock-journal.validation-error"></td>
<td><img src="app-captures/dark/stock-journal.validation-error.webp" width="480" alt="app dark stock-journal.validation-error"></td>
</tr>
</table>

## hc / currencies.new

SSIM 0.7166

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/currencies.new.webp" width="480" alt="mock hc currencies.new"></td>
<td><img src="app-captures/hc/currencies.new.webp" width="480" alt="app hc currencies.new"></td>
</tr>
</table>

## light / palette.default

SSIM 0.7170

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/palette.default.webp" width="480" alt="mock light palette.default"></td>
<td><img src="app-captures/light/palette.default.webp" width="480" alt="app light palette.default"></td>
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

## hc / tds.return-abroad

SSIM 0.7172

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.return-abroad.webp" width="480" alt="mock hc tds.return-abroad"></td>
<td><img src="app-captures/hc/tds.return-abroad.webp" width="480" alt="app hc tds.return-abroad"></td>
</tr>
</table>

## hc / tds.role

SSIM 0.7172

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.role.webp" width="480" alt="mock hc tds.role"></td>
<td><img src="app-captures/hc/tds.role.webp" width="480" alt="app hc tds.role"></td>
</tr>
</table>

## hc / import.wizard-map

SSIM 0.7172

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.wizard-map.webp" width="480" alt="mock hc import.wizard-map"></td>
<td><img src="app-captures/hc/import.wizard-map.webp" width="480" alt="app hc import.wizard-map"></td>
</tr>
</table>

## dark / payroll.pay-head-refused

SSIM 0.7173

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.pay-head-refused.webp" width="480" alt="mock dark payroll.pay-head-refused"></td>
<td><img src="app-captures/dark/payroll.pay-head-refused.webp" width="480" alt="app dark payroll.pay-head-refused"></td>
</tr>
</table>

## hc / balance-sheet.ledger-quarterly-configure

SSIM 0.7175

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.ledger-quarterly-configure.webp" width="480" alt="mock hc balance-sheet.ledger-quarterly-configure"></td>
<td><img src="app-captures/hc/balance-sheet.ledger-quarterly-configure.webp" width="480" alt="app hc balance-sheet.ledger-quarterly-configure"></td>
</tr>
</table>

## hc / physical-stock.batch

SSIM 0.7176

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/physical-stock.batch.webp" width="480" alt="mock hc physical-stock.batch"></td>
<td><img src="app-captures/hc/physical-stock.batch.webp" width="480" alt="app hc physical-stock.batch"></td>
</tr>
</table>

## hc / contra.default

SSIM 0.7176

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/contra.default.webp" width="480" alt="mock hc contra.default"></td>
<td><img src="app-captures/hc/contra.default.webp" width="480" alt="app hc contra.default"></td>
</tr>
</table>

## dark / cash-flow.default

SSIM 0.7178

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cash-flow.default.webp" width="480" alt="mock dark cash-flow.default"></td>
<td><img src="app-captures/dark/cash-flow.default.webp" width="480" alt="app dark cash-flow.default"></td>
</tr>
</table>

## dark / hi.balance-sheet.default

SSIM 0.7179

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.balance-sheet.default.webp" width="480" alt="mock dark hi.balance-sheet.default"></td>
<td><img src="app-captures/dark/hi.balance-sheet.default.webp" width="480" alt="app dark hi.balance-sheet.default"></td>
</tr>
</table>

## dark / payroll.process

SSIM 0.7179

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.process.webp" width="480" alt="mock dark payroll.process"></td>
<td><img src="app-captures/dark/payroll.process.webp" width="480" alt="app dark payroll.process"></td>
</tr>
</table>

## light / ai.purchase-bill.cloud-reading

SSIM 0.7181

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.purchase-bill.cloud-reading.webp" width="480" alt="mock light ai.purchase-bill.cloud-reading"></td>
<td><img src="app-captures/light/ai.purchase-bill.cloud-reading.webp" width="480" alt="app light ai.purchase-bill.cloud-reading"></td>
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

## dark / balance-sheet.ledger-monthly-auto-column

SSIM 0.7191

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-monthly-auto-column.webp" width="480" alt="mock dark balance-sheet.ledger-monthly-auto-column"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-monthly-auto-column.webp" width="480" alt="app dark balance-sheet.ledger-monthly-auto-column"></td>
</tr>
</table>

## light / payroll.pay-head-refused

SSIM 0.7192

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.pay-head-refused.webp" width="480" alt="mock light payroll.pay-head-refused"></td>
<td><img src="app-captures/light/payroll.pay-head-refused.webp" width="480" alt="app light payroll.pay-head-refused"></td>
</tr>
</table>

## hc / journal.multi-user

SSIM 0.7192

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.multi-user.webp" width="480" alt="mock hc journal.multi-user"></td>
<td><img src="app-captures/hc/journal.multi-user.webp" width="480" alt="app hc journal.multi-user"></td>
</tr>
</table>

## hc / ai.quick-entry.not-installed

SSIM 0.7193

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.quick-entry.not-installed.webp" width="480" alt="mock hc ai.quick-entry.not-installed"></td>
<td><img src="app-captures/hc/ai.quick-entry.not-installed.webp" width="480" alt="app hc ai.quick-entry.not-installed"></td>
</tr>
</table>

## light / journal.tds

SSIM 0.7200

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.tds.webp" width="480" alt="mock light journal.tds"></td>
<td><img src="app-captures/light/journal.tds.webp" width="480" alt="app light journal.tds"></td>
</tr>
</table>

## dark / masters.items

SSIM 0.7200

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.items.webp" width="480" alt="mock dark masters.items"></td>
<td><img src="app-captures/dark/masters.items.webp" width="480" alt="app dark masters.items"></td>
</tr>
</table>

## light / tds.payment

SSIM 0.7201

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.payment.webp" width="480" alt="mock light tds.payment"></td>
<td><img src="app-captures/light/tds.payment.webp" width="480" alt="app light tds.payment"></td>
</tr>
</table>

## dark / purchase.default

SSIM 0.7204

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/purchase.default.webp" width="480" alt="mock dark purchase.default"></td>
<td><img src="app-captures/dark/purchase.default.webp" width="480" alt="app dark purchase.default"></td>
</tr>
</table>

## hc / journal.alter

SSIM 0.7207

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.alter.webp" width="480" alt="mock hc journal.alter"></td>
<td><img src="app-captures/hc/journal.alter.webp" width="480" alt="app hc journal.alter"></td>
</tr>
</table>

## hc / journal.default

SSIM 0.7208

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.default.webp" width="480" alt="mock hc journal.default"></td>
<td><img src="app-captures/hc/journal.default.webp" width="480" alt="app hc journal.default"></td>
</tr>
</table>

## dark / palette.default

SSIM 0.7208

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/palette.default.webp" width="480" alt="mock dark palette.default"></td>
<td><img src="app-captures/dark/palette.default.webp" width="480" alt="app dark palette.default"></td>
</tr>
</table>

## hc / home.loading-unnamed

SSIM 0.7208

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.loading-unnamed.webp" width="480" alt="mock hc home.loading-unnamed"></td>
<td><img src="app-captures/hc/home.loading-unnamed.webp" width="480" alt="app hc home.loading-unnamed"></td>
</tr>
</table>

## light / payroll.process

SSIM 0.7209

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.process.webp" width="480" alt="mock light payroll.process"></td>
<td><img src="app-captures/light/payroll.process.webp" width="480" alt="app light payroll.process"></td>
</tr>
</table>

## dark / payment.gstin-choose

SSIM 0.7211

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payment.gstin-choose.webp" width="480" alt="mock dark payment.gstin-choose"></td>
<td><img src="app-captures/dark/payment.gstin-choose.webp" width="480" alt="app dark payment.gstin-choose"></td>
</tr>
</table>

## dark / funds-flow.default

SSIM 0.7212

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/funds-flow.default.webp" width="480" alt="mock dark funds-flow.default"></td>
<td><img src="app-captures/dark/funds-flow.default.webp" width="480" alt="app dark funds-flow.default"></td>
</tr>
</table>

## light / payroll.employee-create

SSIM 0.7213

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.employee-create.webp" width="480" alt="mock light payroll.employee-create"></td>
<td><img src="app-captures/light/payroll.employee-create.webp" width="480" alt="app light payroll.employee-create"></td>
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

## light / security.off-confirm

SSIM 0.7220

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.off-confirm.webp" width="480" alt="mock light security.off-confirm"></td>
<td><img src="app-captures/light/security.off-confirm.webp" width="480" alt="app light security.off-confirm"></td>
</tr>
</table>

## dark / stock-journal.batch

SSIM 0.7223

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.batch.webp" width="480" alt="mock dark stock-journal.batch"></td>
<td><img src="app-captures/dark/stock-journal.batch.webp" width="480" alt="app dark stock-journal.batch"></td>
</tr>
</table>

## hc / tds.payment

SSIM 0.7225

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.payment.webp" width="480" alt="mock hc tds.payment"></td>
<td><img src="app-captures/hc/tds.payment.webp" width="480" alt="app hc tds.payment"></td>
</tr>
</table>

## dark / payroll.employee-create

SSIM 0.7227

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.employee-create.webp" width="480" alt="mock dark payroll.employee-create"></td>
<td><img src="app-captures/dark/payroll.employee-create.webp" width="480" alt="app dark payroll.employee-create"></td>
</tr>
</table>

## light / masters.items

SSIM 0.7227

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.items.webp" width="480" alt="mock light masters.items"></td>
<td><img src="app-captures/light/masters.items.webp" width="480" alt="app light masters.items"></td>
</tr>
</table>

## light / masters.loading

SSIM 0.7228

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.loading.webp" width="480" alt="mock light masters.loading"></td>
<td><img src="app-captures/light/masters.loading.webp" width="480" alt="app light masters.loading"></td>
</tr>
</table>

## dark / journal.alter-tds

SSIM 0.7230

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.alter-tds.webp" width="480" alt="mock dark journal.alter-tds"></td>
<td><img src="app-captures/dark/journal.alter-tds.webp" width="480" alt="app dark journal.alter-tds"></td>
</tr>
</table>

## light / day-book.cancelled

SSIM 0.7232

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/day-book.cancelled.webp" width="480" alt="mock light day-book.cancelled"></td>
<td><img src="app-captures/light/day-book.cancelled.webp" width="480" alt="app light day-book.cancelled"></td>
</tr>
</table>

## light / purchase.reverse-charge-f12-yes

SSIM 0.7232

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/purchase.reverse-charge-f12-yes.webp" width="480" alt="mock light purchase.reverse-charge-f12-yes"></td>
<td><img src="app-captures/light/purchase.reverse-charge-f12-yes.webp" width="480" alt="app light purchase.reverse-charge-f12-yes"></td>
</tr>
</table>

## hc / tds.payment-no-mode

SSIM 0.7233

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.payment-no-mode.webp" width="480" alt="mock hc tds.payment-no-mode"></td>
<td><img src="app-captures/hc/tds.payment-no-mode.webp" width="480" alt="app hc tds.payment-no-mode"></td>
</tr>
</table>

## light / sales-invoice.no-gst

SSIM 0.7233

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.no-gst.webp" width="480" alt="mock light sales-invoice.no-gst"></td>
<td><img src="app-captures/light/sales-invoice.no-gst.webp" width="480" alt="app light sales-invoice.no-gst"></td>
</tr>
</table>

## light / import.wizard-pull-cancelling

SSIM 0.7234

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.wizard-pull-cancelling.webp" width="480" alt="mock light import.wizard-pull-cancelling"></td>
<td><img src="app-captures/light/import.wizard-pull-cancelling.webp" width="480" alt="app light import.wizard-pull-cancelling"></td>
</tr>
</table>

## light / import.wizard-pulling

SSIM 0.7238

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.wizard-pulling.webp" width="480" alt="mock light import.wizard-pulling"></td>
<td><img src="app-captures/light/import.wizard-pulling.webp" width="480" alt="app light import.wizard-pulling"></td>
</tr>
</table>

## light / payroll.settings-new

SSIM 0.7240

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.settings-new.webp" width="480" alt="mock light payroll.settings-new"></td>
<td><img src="app-captures/light/payroll.settings-new.webp" width="480" alt="app light payroll.settings-new"></td>
</tr>
</table>

## light / purchase.reverse-charge

SSIM 0.7242

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/purchase.reverse-charge.webp" width="480" alt="mock light purchase.reverse-charge"></td>
<td><img src="app-captures/light/purchase.reverse-charge.webp" width="480" alt="app light purchase.reverse-charge"></td>
</tr>
</table>

## hc / currencies.ledger

SSIM 0.7242

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/currencies.ledger.webp" width="480" alt="mock hc currencies.ledger"></td>
<td><img src="app-captures/hc/currencies.ledger.webp" width="480" alt="app hc currencies.ledger"></td>
</tr>
</table>

## light / ai.purchase-bill.cloud-send

SSIM 0.7243

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.purchase-bill.cloud-send.webp" width="480" alt="mock light ai.purchase-bill.cloud-send"></td>
<td><img src="app-captures/light/ai.purchase-bill.cloud-send.webp" width="480" alt="app light ai.purchase-bill.cloud-send"></td>
</tr>
</table>

## hc / cheque-book.printed

SSIM 0.7244

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cheque-book.printed.webp" width="480" alt="mock hc cheque-book.printed"></td>
<td><img src="app-captures/hc/cheque-book.printed.webp" width="480" alt="app hc cheque-book.printed"></td>
</tr>
</table>

## hc / import.wizard-detected

SSIM 0.7246

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.wizard-detected.webp" width="480" alt="mock hc import.wizard-detected"></td>
<td><img src="app-captures/hc/import.wizard-detected.webp" width="480" alt="app hc import.wizard-detected"></td>
</tr>
</table>

## light / payment.default

SSIM 0.7248

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.default.webp" width="480" alt="mock light payment.default"></td>
<td><img src="app-captures/light/payment.default.webp" width="480" alt="app light payment.default"></td>
</tr>
</table>

## light / journal.tds-abroad

SSIM 0.7250

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.tds-abroad.webp" width="480" alt="mock light journal.tds-abroad"></td>
<td><img src="app-captures/light/journal.tds-abroad.webp" width="480" alt="app light journal.tds-abroad"></td>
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

## hc / payment.account-list

SSIM 0.7253

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payment.account-list.webp" width="480" alt="mock hc payment.account-list"></td>
<td><img src="app-captures/hc/payment.account-list.webp" width="480" alt="app hc payment.account-list"></td>
</tr>
</table>

## light / gst.recon-reverse-charge

SSIM 0.7254

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.recon-reverse-charge.webp" width="480" alt="mock light gst.recon-reverse-charge"></td>
<td><img src="app-captures/light/gst.recon-reverse-charge.webp" width="480" alt="app light gst.recon-reverse-charge"></td>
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

## hc / order-outstanding.preclose

SSIM 0.7258

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/order-outstanding.preclose.webp" width="480" alt="mock hc order-outstanding.preclose"></td>
<td><img src="app-captures/hc/order-outstanding.preclose.webp" width="480" alt="app hc order-outstanding.preclose"></td>
</tr>
</table>

## hc / journal.manual-override

SSIM 0.7258

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.manual-override.webp" width="480" alt="mock hc journal.manual-override"></td>
<td><img src="app-captures/hc/journal.manual-override.webp" width="480" alt="app hc journal.manual-override"></td>
</tr>
</table>

## light / outstanding.loading

SSIM 0.7260

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/outstanding.loading.webp" width="480" alt="mock light outstanding.loading"></td>
<td><img src="app-captures/light/outstanding.loading.webp" width="480" alt="app light outstanding.loading"></td>
</tr>
</table>

## hc / backup.loading

SSIM 0.7261

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.loading.webp" width="480" alt="mock hc backup.loading"></td>
<td><img src="app-captures/hc/backup.loading.webp" width="480" alt="app hc backup.loading"></td>
</tr>
</table>

## dark / payroll.settings-new

SSIM 0.7261

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.settings-new.webp" width="480" alt="mock dark payroll.settings-new"></td>
<td><img src="app-captures/dark/payroll.settings-new.webp" width="480" alt="app dark payroll.settings-new"></td>
</tr>
</table>

## light / gst.recon

SSIM 0.7272

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.recon.webp" width="480" alt="mock light gst.recon"></td>
<td><img src="app-captures/light/gst.recon.webp" width="480" alt="app light gst.recon"></td>
</tr>
</table>

## hc / payroll.features-refused

SSIM 0.7274

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.features-refused.webp" width="480" alt="mock hc payroll.features-refused"></td>
<td><img src="app-captures/hc/payroll.features-refused.webp" width="480" alt="app hc payroll.features-refused"></td>
</tr>
</table>

## hc / stock-note.batch

SSIM 0.7277

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.batch.webp" width="480" alt="mock hc stock-note.batch"></td>
<td><img src="app-captures/hc/stock-note.batch.webp" width="480" alt="app hc stock-note.batch"></td>
</tr>
</table>

## light / journal.bill-wise

SSIM 0.7280

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.bill-wise.webp" width="480" alt="mock light journal.bill-wise"></td>
<td><img src="app-captures/light/journal.bill-wise.webp" width="480" alt="app light journal.bill-wise"></td>
</tr>
</table>

## light / gst.cmp08-no-category

SSIM 0.7281

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.cmp08-no-category.webp" width="480" alt="mock light gst.cmp08-no-category"></td>
<td><img src="app-captures/light/gst.cmp08-no-category.webp" width="480" alt="app light gst.cmp08-no-category"></td>
</tr>
</table>

## light / payroll.pay-slip

SSIM 0.7282

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.pay-slip.webp" width="480" alt="mock light payroll.pay-slip"></td>
<td><img src="app-captures/light/payroll.pay-slip.webp" width="480" alt="app light payroll.pay-slip"></td>
</tr>
</table>

## hc / price-list.new-level

SSIM 0.7284

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/price-list.new-level.webp" width="480" alt="mock hc price-list.new-level"></td>
<td><img src="app-captures/hc/price-list.new-level.webp" width="480" alt="app hc price-list.new-level"></td>
</tr>
</table>

## dark / trial-balance.loading

SSIM 0.7285

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/trial-balance.loading.webp" width="480" alt="mock dark trial-balance.loading"></td>
<td><img src="app-captures/dark/trial-balance.loading.webp" width="480" alt="app dark trial-balance.loading"></td>
</tr>
</table>

## light / payroll.attendance-voucher

SSIM 0.7285

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.attendance-voucher.webp" width="480" alt="mock light payroll.attendance-voucher"></td>
<td><img src="app-captures/light/payroll.attendance-voucher.webp" width="480" alt="app light payroll.attendance-voucher"></td>
</tr>
</table>

## hc / ai.ask.failed

SSIM 0.7286

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.ask.failed.webp" width="480" alt="mock hc ai.ask.failed"></td>
<td><img src="app-captures/hc/ai.ask.failed.webp" width="480" alt="app hc ai.ask.failed"></td>
</tr>
</table>

## dark / payroll.pay-slip

SSIM 0.7287

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.pay-slip.webp" width="480" alt="mock dark payroll.pay-slip"></td>
<td><img src="app-captures/dark/payroll.pay-slip.webp" width="480" alt="app dark payroll.pay-slip"></td>
</tr>
</table>

## hc / masters.overseas-party

SSIM 0.7287

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.overseas-party.webp" width="480" alt="mock hc masters.overseas-party"></td>
<td><img src="app-captures/hc/masters.overseas-party.webp" width="480" alt="app hc masters.overseas-party"></td>
</tr>
</table>

## hc / cheque-book.removed

SSIM 0.7288

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cheque-book.removed.webp" width="480" alt="mock hc cheque-book.removed"></td>
<td><img src="app-captures/hc/cheque-book.removed.webp" width="480" alt="app hc cheque-book.removed"></td>
</tr>
</table>

## dark / price-list.default

SSIM 0.7288

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/price-list.default.webp" width="480" alt="mock dark price-list.default"></td>
<td><img src="app-captures/dark/price-list.default.webp" width="480" alt="app dark price-list.default"></td>
</tr>
</table>

## light / debit-note.validation-error

SSIM 0.7291

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/debit-note.validation-error.webp" width="480" alt="mock light debit-note.validation-error"></td>
<td><img src="app-captures/light/debit-note.validation-error.webp" width="480" alt="app light debit-note.validation-error"></td>
</tr>
</table>

## dark / balance-sheet.ledger

SSIM 0.7292

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger.webp" width="480" alt="mock dark balance-sheet.ledger"></td>
<td><img src="app-captures/dark/balance-sheet.ledger.webp" width="480" alt="app dark balance-sheet.ledger"></td>
</tr>
</table>

## light / credit-note.validation-error

SSIM 0.7295

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/credit-note.validation-error.webp" width="480" alt="mock light credit-note.validation-error"></td>
<td><img src="app-captures/light/credit-note.validation-error.webp" width="480" alt="app light credit-note.validation-error"></td>
</tr>
</table>

## hc / day-book.type

SSIM 0.7301

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/day-book.type.webp" width="480" alt="mock hc day-book.type"></td>
<td><img src="app-captures/hc/day-book.type.webp" width="480" alt="app hc day-book.type"></td>
</tr>
</table>

## light / stock-journal.manual-override

SSIM 0.7303

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.manual-override.webp" width="480" alt="mock light stock-journal.manual-override"></td>
<td><img src="app-captures/light/stock-journal.manual-override.webp" width="480" alt="app light stock-journal.manual-override"></td>
</tr>
</table>

## dark / journal.tds

SSIM 0.7306

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.tds.webp" width="480" alt="mock dark journal.tds"></td>
<td><img src="app-captures/dark/journal.tds.webp" width="480" alt="app dark journal.tds"></td>
</tr>
</table>

## dark / security.off-confirm

SSIM 0.7306

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.off-confirm.webp" width="480" alt="mock dark security.off-confirm"></td>
<td><img src="app-captures/dark/security.off-confirm.webp" width="480" alt="app dark security.off-confirm"></td>
</tr>
</table>

## dark / gst.recon-reverse-charge

SSIM 0.7307

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.recon-reverse-charge.webp" width="480" alt="mock dark gst.recon-reverse-charge"></td>
<td><img src="app-captures/dark/gst.recon-reverse-charge.webp" width="480" alt="app dark gst.recon-reverse-charge"></td>
</tr>
</table>

## hc / day-book.cancel-question

SSIM 0.7308

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/day-book.cancel-question.webp" width="480" alt="mock hc day-book.cancel-question"></td>
<td><img src="app-captures/hc/day-book.cancel-question.webp" width="480" alt="app hc day-book.cancel-question"></td>
</tr>
</table>

## dark / sales-invoice.no-gst

SSIM 0.7310

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.no-gst.webp" width="480" alt="mock dark sales-invoice.no-gst"></td>
<td><img src="app-captures/dark/sales-invoice.no-gst.webp" width="480" alt="app dark sales-invoice.no-gst"></td>
</tr>
</table>

## light / balance-sheet.ledger

SSIM 0.7311

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.ledger.webp" width="480" alt="mock light balance-sheet.ledger"></td>
<td><img src="app-captures/light/balance-sheet.ledger.webp" width="480" alt="app light balance-sheet.ledger"></td>
</tr>
</table>

## dark / payroll.pick-employee

SSIM 0.7313

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.pick-employee.webp" width="480" alt="mock dark payroll.pick-employee"></td>
<td><img src="app-captures/dark/payroll.pick-employee.webp" width="480" alt="app dark payroll.pick-employee"></td>
</tr>
</table>

## light / bom.default

SSIM 0.7314

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bom.default.webp" width="480" alt="mock light bom.default"></td>
<td><img src="app-captures/light/bom.default.webp" width="480" alt="app light bom.default"></td>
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

## dark / palette.search

SSIM 0.7315

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/palette.search.webp" width="480" alt="mock dark palette.search"></td>
<td><img src="app-captures/dark/palette.search.webp" width="480" alt="app dark palette.search"></td>
</tr>
</table>

## light / audit.loading

SSIM 0.7315

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/audit.loading.webp" width="480" alt="mock light audit.loading"></td>
<td><img src="app-captures/light/audit.loading.webp" width="480" alt="app light audit.loading"></td>
</tr>
</table>

## dark / import.wizard-pull-cancelling

SSIM 0.7317

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.wizard-pull-cancelling.webp" width="480" alt="mock dark import.wizard-pull-cancelling"></td>
<td><img src="app-captures/dark/import.wizard-pull-cancelling.webp" width="480" alt="app dark import.wizard-pull-cancelling"></td>
</tr>
</table>

## light / palette.commands

SSIM 0.7317

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/palette.commands.webp" width="480" alt="mock light palette.commands"></td>
<td><img src="app-captures/light/palette.commands.webp" width="480" alt="app light palette.commands"></td>
</tr>
</table>

## hc / payroll.pick-month

SSIM 0.7318

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.pick-month.webp" width="480" alt="mock hc payroll.pick-month"></td>
<td><img src="app-captures/hc/payroll.pick-month.webp" width="480" alt="app hc payroll.pick-month"></td>
</tr>
</table>

## light / balance-sheet.group

SSIM 0.7319

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.group.webp" width="480" alt="mock light balance-sheet.group"></td>
<td><img src="app-captures/light/balance-sheet.group.webp" width="480" alt="app light balance-sheet.group"></td>
</tr>
</table>

## dark / day-book.cancelled

SSIM 0.7320

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/day-book.cancelled.webp" width="480" alt="mock dark day-book.cancelled"></td>
<td><img src="app-captures/dark/day-book.cancelled.webp" width="480" alt="app dark day-book.cancelled"></td>
</tr>
</table>

## hc / gst.recon-explain-asking

SSIM 0.7320

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.recon-explain-asking.webp" width="480" alt="mock hc gst.recon-explain-asking"></td>
<td><img src="app-captures/hc/gst.recon-explain-asking.webp" width="480" alt="app hc gst.recon-explain-asking"></td>
</tr>
</table>

## dark / import.wizard-pulling

SSIM 0.7320

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.wizard-pulling.webp" width="480" alt="mock dark import.wizard-pulling"></td>
<td><img src="app-captures/dark/import.wizard-pulling.webp" width="480" alt="app dark import.wizard-pulling"></td>
</tr>
</table>

## dark / masters.loading

SSIM 0.7321

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.loading.webp" width="480" alt="mock dark masters.loading"></td>
<td><img src="app-captures/dark/masters.loading.webp" width="480" alt="app dark masters.loading"></td>
</tr>
</table>

## light / payroll.pick-employee

SSIM 0.7321

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.pick-employee.webp" width="480" alt="mock light payroll.pick-employee"></td>
<td><img src="app-captures/light/payroll.pick-employee.webp" width="480" alt="app light payroll.pick-employee"></td>
</tr>
</table>

## hc / backup.updates-failed

SSIM 0.7323

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.updates-failed.webp" width="480" alt="mock hc backup.updates-failed"></td>
<td><img src="app-captures/hc/backup.updates-failed.webp" width="480" alt="app hc backup.updates-failed"></td>
</tr>
</table>

## dark / gst.cmp08-no-category

SSIM 0.7323

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.cmp08-no-category.webp" width="480" alt="mock dark gst.cmp08-no-category"></td>
<td><img src="app-captures/dark/gst.cmp08-no-category.webp" width="480" alt="app dark gst.cmp08-no-category"></td>
</tr>
</table>

## hc / day-book.default

SSIM 0.7324

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/day-book.default.webp" width="480" alt="mock hc day-book.default"></td>
<td><img src="app-captures/hc/day-book.default.webp" width="480" alt="app hc day-book.default"></td>
</tr>
</table>

## hc / physical-stock.validation-error

SSIM 0.7326

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/physical-stock.validation-error.webp" width="480" alt="mock hc physical-stock.validation-error"></td>
<td><img src="app-captures/hc/physical-stock.validation-error.webp" width="480" alt="app hc physical-stock.validation-error"></td>
</tr>
</table>

## hc / balance-sheet.ledger-quarterly-total

SSIM 0.7327

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.ledger-quarterly-total.webp" width="480" alt="mock hc balance-sheet.ledger-quarterly-total"></td>
<td><img src="app-captures/hc/balance-sheet.ledger-quarterly-total.webp" width="480" alt="app hc balance-sheet.ledger-quarterly-total"></td>
</tr>
</table>

## hc / setup.new-tab

SSIM 0.7331

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.new-tab.webp" width="480" alt="mock hc setup.new-tab"></td>
<td><img src="app-captures/hc/setup.new-tab.webp" width="480" alt="app hc setup.new-tab"></td>
</tr>
</table>

## hc / hi.payment.account-list

SSIM 0.7332

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.payment.account-list.webp" width="480" alt="mock hc hi.payment.account-list"></td>
<td><img src="app-captures/hc/hi.payment.account-list.webp" width="480" alt="app hc hi.payment.account-list"></td>
</tr>
</table>

## dark / palette.voucher

SSIM 0.7332

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/palette.voucher.webp" width="480" alt="mock dark palette.voucher"></td>
<td><img src="app-captures/dark/palette.voucher.webp" width="480" alt="app dark palette.voucher"></td>
</tr>
</table>

## dark / gst.recon

SSIM 0.7335

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.recon.webp" width="480" alt="mock dark gst.recon"></td>
<td><img src="app-captures/dark/gst.recon.webp" width="480" alt="app dark gst.recon"></td>
</tr>
</table>

## light / balance-sheet.voucher-preclose

SSIM 0.7335

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-preclose.webp" width="480" alt="mock light balance-sheet.voucher-preclose"></td>
<td><img src="app-captures/light/balance-sheet.voucher-preclose.webp" width="480" alt="app light balance-sheet.voucher-preclose"></td>
</tr>
</table>

## hc / cheque-book.layout-form

SSIM 0.7336

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cheque-book.layout-form.webp" width="480" alt="mock hc cheque-book.layout-form"></td>
<td><img src="app-captures/hc/cheque-book.layout-form.webp" width="480" alt="app hc cheque-book.layout-form"></td>
</tr>
</table>

## light / sales-invoice.no-gst-as-voucher

SSIM 0.7340

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.no-gst-as-voucher.webp" width="480" alt="mock light sales-invoice.no-gst-as-voucher"></td>
<td><img src="app-captures/light/sales-invoice.no-gst-as-voucher.webp" width="480" alt="app light sales-invoice.no-gst-as-voucher"></td>
</tr>
</table>

## dark / purchase.reverse-charge-f12-yes

SSIM 0.7342

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/purchase.reverse-charge-f12-yes.webp" width="480" alt="mock dark purchase.reverse-charge-f12-yes"></td>
<td><img src="app-captures/dark/purchase.reverse-charge-f12-yes.webp" width="480" alt="app dark purchase.reverse-charge-f12-yes"></td>
</tr>
</table>

## hc / balance-sheet.ledger-quarterly

SSIM 0.7342

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/balance-sheet.ledger-quarterly.webp" width="480" alt="mock hc balance-sheet.ledger-quarterly"></td>
<td><img src="app-captures/hc/balance-sheet.ledger-quarterly.webp" width="480" alt="app hc balance-sheet.ledger-quarterly"></td>
</tr>
</table>

## light / balance-sheet.group-auto-column

SSIM 0.7343

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.group-auto-column.webp" width="480" alt="mock light balance-sheet.group-auto-column"></td>
<td><img src="app-captures/light/balance-sheet.group-auto-column.webp" width="480" alt="app light balance-sheet.group-auto-column"></td>
</tr>
</table>

## hc / tds.challan-book-entry

SSIM 0.7344

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.challan-book-entry.webp" width="480" alt="mock hc tds.challan-book-entry"></td>
<td><img src="app-captures/hc/tds.challan-book-entry.webp" width="480" alt="app hc tds.challan-book-entry"></td>
</tr>
</table>

## dark / payroll.attendance-voucher

SSIM 0.7345

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.attendance-voucher.webp" width="480" alt="mock dark payroll.attendance-voucher"></td>
<td><img src="app-captures/dark/payroll.attendance-voucher.webp" width="480" alt="app dark payroll.attendance-voucher"></td>
</tr>
</table>

## hc / masters.ledger-detail

SSIM 0.7347

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.ledger-detail.webp" width="480" alt="mock hc masters.ledger-detail"></td>
<td><img src="app-captures/hc/masters.ledger-detail.webp" width="480" alt="app hc masters.ledger-detail"></td>
</tr>
</table>

## dark / payment.default

SSIM 0.7349

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payment.default.webp" width="480" alt="mock dark payment.default"></td>
<td><img src="app-captures/dark/payment.default.webp" width="480" alt="app dark payment.default"></td>
</tr>
</table>

## dark / purchase.reverse-charge

SSIM 0.7352

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/purchase.reverse-charge.webp" width="480" alt="mock dark purchase.reverse-charge"></td>
<td><img src="app-captures/dark/purchase.reverse-charge.webp" width="480" alt="app dark purchase.reverse-charge"></td>
</tr>
</table>

## hc / tds.challan-reconcile

SSIM 0.7354

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.challan-reconcile.webp" width="480" alt="mock hc tds.challan-reconcile"></td>
<td><img src="app-captures/hc/tds.challan-reconcile.webp" width="480" alt="app hc tds.challan-reconcile"></td>
</tr>
</table>

## hc / masters.voucher-type-alter

SSIM 0.7358

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.voucher-type-alter.webp" width="480" alt="mock hc masters.voucher-type-alter"></td>
<td><img src="app-captures/hc/masters.voucher-type-alter.webp" width="480" alt="app hc masters.voucher-type-alter"></td>
</tr>
</table>

## dark / debit-note.validation-error

SSIM 0.7358

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/debit-note.validation-error.webp" width="480" alt="mock dark debit-note.validation-error"></td>
<td><img src="app-captures/dark/debit-note.validation-error.webp" width="480" alt="app dark debit-note.validation-error"></td>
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

## dark / credit-note.validation-error

SSIM 0.7360

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/credit-note.validation-error.webp" width="480" alt="mock dark credit-note.validation-error"></td>
<td><img src="app-captures/dark/credit-note.validation-error.webp" width="480" alt="app dark credit-note.validation-error"></td>
</tr>
</table>

## hc / currencies.voucher-class

SSIM 0.7363

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/currencies.voucher-class.webp" width="480" alt="mock hc currencies.voucher-class"></td>
<td><img src="app-captures/hc/currencies.voucher-class.webp" width="480" alt="app hc currencies.voucher-class"></td>
</tr>
</table>

## light / tds.role-specified

SSIM 0.7365

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.role-specified.webp" width="480" alt="mock light tds.role-specified"></td>
<td><img src="app-captures/light/tds.role-specified.webp" width="480" alt="app light tds.role-specified"></td>
</tr>
</table>

## dark / journal.tds-abroad

SSIM 0.7369

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.tds-abroad.webp" width="480" alt="mock dark journal.tds-abroad"></td>
<td><img src="app-captures/dark/journal.tds-abroad.webp" width="480" alt="app dark journal.tds-abroad"></td>
</tr>
</table>

## light / day-book.type

SSIM 0.7371

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/day-book.type.webp" width="480" alt="mock light day-book.type"></td>
<td><img src="app-captures/light/day-book.type.webp" width="480" alt="app light day-book.type"></td>
</tr>
</table>

## hc / physical-stock.manual-override

SSIM 0.7373

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/physical-stock.manual-override.webp" width="480" alt="mock hc physical-stock.manual-override"></td>
<td><img src="app-captures/hc/physical-stock.manual-override.webp" width="480" alt="app hc physical-stock.manual-override"></td>
</tr>
</table>

## dark / payroll.employee-refused

SSIM 0.7375

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.employee-refused.webp" width="480" alt="mock dark payroll.employee-refused"></td>
<td><img src="app-captures/dark/payroll.employee-refused.webp" width="480" alt="app dark payroll.employee-refused"></td>
</tr>
</table>

## dark / palette.no-results

SSIM 0.7379

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/palette.no-results.webp" width="480" alt="mock dark palette.no-results"></td>
<td><img src="app-captures/dark/palette.no-results.webp" width="480" alt="app dark palette.no-results"></td>
</tr>
</table>

## dark / payroll.attendance-refused

SSIM 0.7381

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.attendance-refused.webp" width="480" alt="mock dark payroll.attendance-refused"></td>
<td><img src="app-captures/dark/payroll.attendance-refused.webp" width="480" alt="app dark payroll.attendance-refused"></td>
</tr>
</table>

## dark / profit-and-loss.loading

SSIM 0.7386

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.loading.webp" width="480" alt="mock dark profit-and-loss.loading"></td>
<td><img src="app-captures/dark/profit-and-loss.loading.webp" width="480" alt="app dark profit-and-loss.loading"></td>
</tr>
</table>

## dark / payroll.multi-create-refused

SSIM 0.7387

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.multi-create-refused.webp" width="480" alt="mock dark payroll.multi-create-refused"></td>
<td><img src="app-captures/dark/payroll.multi-create-refused.webp" width="480" alt="app dark payroll.multi-create-refused"></td>
</tr>
</table>

## dark / tds.role

SSIM 0.7388

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.role.webp" width="480" alt="mock dark tds.role"></td>
<td><img src="app-captures/dark/tds.role.webp" width="480" alt="app dark tds.role"></td>
</tr>
</table>

## hc / masters.deemed-export-sales-ledger

SSIM 0.7390

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.deemed-export-sales-ledger.webp" width="480" alt="mock hc masters.deemed-export-sales-ledger"></td>
<td><img src="app-captures/hc/masters.deemed-export-sales-ledger.webp" width="480" alt="app hc masters.deemed-export-sales-ledger"></td>
</tr>
</table>

## dark / sales-invoice.no-gst-as-voucher

SSIM 0.7393

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.no-gst-as-voucher.webp" width="480" alt="mock dark sales-invoice.no-gst-as-voucher"></td>
<td><img src="app-captures/dark/sales-invoice.no-gst-as-voucher.webp" width="480" alt="app dark sales-invoice.no-gst-as-voucher"></td>
</tr>
</table>

## dark / journal.bill-wise

SSIM 0.7394

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.bill-wise.webp" width="480" alt="mock dark journal.bill-wise"></td>
<td><img src="app-captures/dark/journal.bill-wise.webp" width="480" alt="app dark journal.bill-wise"></td>
</tr>
</table>

## light / payroll.employee-refused

SSIM 0.7404

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.employee-refused.webp" width="480" alt="mock light payroll.employee-refused"></td>
<td><img src="app-captures/light/payroll.employee-refused.webp" width="480" alt="app light payroll.employee-refused"></td>
</tr>
</table>

## light / payroll.multi-create-refused

SSIM 0.7406

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.multi-create-refused.webp" width="480" alt="mock light payroll.multi-create-refused"></td>
<td><img src="app-captures/light/payroll.multi-create-refused.webp" width="480" alt="app light payroll.multi-create-refused"></td>
</tr>
</table>

## dark / party-docs.reminder

SSIM 0.7406

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/party-docs.reminder.webp" width="480" alt="mock dark party-docs.reminder"></td>
<td><img src="app-captures/dark/party-docs.reminder.webp" width="480" alt="app dark party-docs.reminder"></td>
</tr>
</table>

## dark / tds.payment-no-mode

SSIM 0.7406

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.payment-no-mode.webp" width="480" alt="mock dark tds.payment-no-mode"></td>
<td><img src="app-captures/dark/tds.payment-no-mode.webp" width="480" alt="app dark tds.payment-no-mode"></td>
</tr>
</table>

## hc / budgets.removed

SSIM 0.7410

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budgets.removed.webp" width="480" alt="mock hc budgets.removed"></td>
<td><img src="app-captures/hc/budgets.removed.webp" width="480" alt="app hc budgets.removed"></td>
</tr>
</table>

## hc / ai.quick-entry.read-failed

SSIM 0.7410

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.quick-entry.read-failed.webp" width="480" alt="mock hc ai.quick-entry.read-failed"></td>
<td><img src="app-captures/hc/ai.quick-entry.read-failed.webp" width="480" alt="app hc ai.quick-entry.read-failed"></td>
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

## hc / physical-stock.alter

SSIM 0.7414

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/physical-stock.alter.webp" width="480" alt="mock hc physical-stock.alter"></td>
<td><img src="app-captures/hc/physical-stock.alter.webp" width="480" alt="app hc physical-stock.alter"></td>
</tr>
</table>

## light / party-docs.reminder

SSIM 0.7414

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/party-docs.reminder.webp" width="480" alt="mock light party-docs.reminder"></td>
<td><img src="app-captures/light/party-docs.reminder.webp" width="480" alt="app light party-docs.reminder"></td>
</tr>
</table>

## dark / stock-journal.manual-override

SSIM 0.7414

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.manual-override.webp" width="480" alt="mock dark stock-journal.manual-override"></td>
<td><img src="app-captures/dark/stock-journal.manual-override.webp" width="480" alt="app dark stock-journal.manual-override"></td>
</tr>
</table>

## light / purchase.reverse-charge-no-date

SSIM 0.7415

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/purchase.reverse-charge-no-date.webp" width="480" alt="mock light purchase.reverse-charge-no-date"></td>
<td><img src="app-captures/light/purchase.reverse-charge-no-date.webp" width="480" alt="app light purchase.reverse-charge-no-date"></td>
</tr>
</table>

## dark / voucher-type-pick.other

SSIM 0.7418

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/voucher-type-pick.other.webp" width="480" alt="mock dark voucher-type-pick.other"></td>
<td><img src="app-captures/dark/voucher-type-pick.other.webp" width="480" alt="app dark voucher-type-pick.other"></td>
</tr>
</table>

## hc / payroll.attendance-autofill

SSIM 0.7422

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.attendance-autofill.webp" width="480" alt="mock hc payroll.attendance-autofill"></td>
<td><img src="app-captures/hc/payroll.attendance-autofill.webp" width="480" alt="app hc payroll.attendance-autofill"></td>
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

## hc / payroll.attendance

SSIM 0.7423

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.attendance.webp" width="480" alt="mock hc payroll.attendance"></td>
<td><img src="app-captures/hc/payroll.attendance.webp" width="480" alt="app hc payroll.attendance"></td>
</tr>
</table>

## hc / payroll.attendance-list

SSIM 0.7423

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.attendance-list.webp" width="480" alt="mock hc payroll.attendance-list"></td>
<td><img src="app-captures/hc/payroll.attendance-list.webp" width="480" alt="app hc payroll.attendance-list"></td>
</tr>
</table>

## hc / ask.gate-reading

SSIM 0.7428

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ask.gate-reading.webp" width="480" alt="mock hc ask.gate-reading"></td>
<td><img src="app-captures/hc/ask.gate-reading.webp" width="480" alt="app hc ask.gate-reading"></td>
</tr>
</table>

## light / tds.loading

SSIM 0.7430

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.loading.webp" width="480" alt="mock light tds.loading"></td>
<td><img src="app-captures/light/tds.loading.webp" width="480" alt="app light tds.loading"></td>
</tr>
</table>

## light / ai.purchase-bill.reading

SSIM 0.7432

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.purchase-bill.reading.webp" width="480" alt="mock light ai.purchase-bill.reading"></td>
<td><img src="app-captures/light/ai.purchase-bill.reading.webp" width="480" alt="app light ai.purchase-bill.reading"></td>
</tr>
</table>

## light / security.encrypted

SSIM 0.7433

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.encrypted.webp" width="480" alt="mock light security.encrypted"></td>
<td><img src="app-captures/light/security.encrypted.webp" width="480" alt="app light security.encrypted"></td>
</tr>
</table>

## light / payroll.attendance-refused

SSIM 0.7433

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.attendance-refused.webp" width="480" alt="mock light payroll.attendance-refused"></td>
<td><img src="app-captures/light/payroll.attendance-refused.webp" width="480" alt="app light payroll.attendance-refused"></td>
</tr>
</table>

## light / payroll.pay-sheet

SSIM 0.7438

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.pay-sheet.webp" width="480" alt="mock light payroll.pay-sheet"></td>
<td><img src="app-captures/light/payroll.pay-sheet.webp" width="480" alt="app light payroll.pay-sheet"></td>
</tr>
</table>

## hc / masters.voucher-type-create

SSIM 0.7439

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.voucher-type-create.webp" width="480" alt="mock hc masters.voucher-type-create"></td>
<td><img src="app-captures/hc/masters.voucher-type-create.webp" width="480" alt="app hc masters.voucher-type-create"></td>
</tr>
</table>

## hc / einvoice.not-set

SSIM 0.7444

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/einvoice.not-set.webp" width="480" alt="mock hc einvoice.not-set"></td>
<td><img src="app-captures/hc/einvoice.not-set.webp" width="480" alt="app hc einvoice.not-set"></td>
</tr>
</table>

## hc / ai.quick-entry.loading

SSIM 0.7447

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.quick-entry.loading.webp" width="480" alt="mock hc ai.quick-entry.loading"></td>
<td><img src="app-captures/hc/ai.quick-entry.loading.webp" width="480" alt="app hc ai.quick-entry.loading"></td>
</tr>
</table>

## hc / import.wizard-last-year

SSIM 0.7448

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.wizard-last-year.webp" width="480" alt="mock hc import.wizard-last-year"></td>
<td><img src="app-captures/hc/import.wizard-last-year.webp" width="480" alt="app hc import.wizard-last-year"></td>
</tr>
</table>

## hc / masters.export-sales-ledger

SSIM 0.7448

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.export-sales-ledger.webp" width="480" alt="mock hc masters.export-sales-ledger"></td>
<td><img src="app-captures/hc/masters.export-sales-ledger.webp" width="480" alt="app hc masters.export-sales-ledger"></td>
</tr>
</table>

## light / tds.payment-no-mode

SSIM 0.7456

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.payment-no-mode.webp" width="480" alt="mock light tds.payment-no-mode"></td>
<td><img src="app-captures/light/tds.payment-no-mode.webp" width="480" alt="app light tds.payment-no-mode"></td>
</tr>
</table>

## hc / physical-stock.counted

SSIM 0.7458

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/physical-stock.counted.webp" width="480" alt="mock hc physical-stock.counted"></td>
<td><img src="app-captures/hc/physical-stock.counted.webp" width="480" alt="app hc physical-stock.counted"></td>
</tr>
</table>

## hc / day-book.delete-refused

SSIM 0.7462

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/day-book.delete-refused.webp" width="480" alt="mock hc day-book.delete-refused"></td>
<td><img src="app-captures/hc/day-book.delete-refused.webp" width="480" alt="app hc day-book.delete-refused"></td>
</tr>
</table>

## hc / masters.rcm-service-ledger

SSIM 0.7462

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.rcm-service-ledger.webp" width="480" alt="mock hc masters.rcm-service-ledger"></td>
<td><img src="app-captures/hc/masters.rcm-service-ledger.webp" width="480" alt="app hc masters.rcm-service-ledger"></td>
</tr>
</table>

## dark / day-book.type

SSIM 0.7463

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/day-book.type.webp" width="480" alt="mock dark day-book.type"></td>
<td><img src="app-captures/dark/day-book.type.webp" width="480" alt="app dark day-book.type"></td>
</tr>
</table>

## dark / bom.default

SSIM 0.7464

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/bom.default.webp" width="480" alt="mock dark bom.default"></td>
<td><img src="app-captures/dark/bom.default.webp" width="480" alt="app dark bom.default"></td>
</tr>
</table>

## hc / masters.party-price-level

SSIM 0.7466

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.party-price-level.webp" width="480" alt="mock hc masters.party-price-level"></td>
<td><img src="app-captures/hc/masters.party-price-level.webp" width="480" alt="app hc masters.party-price-level"></td>
</tr>
</table>

## hc / ai.purchase-bill.rejected

SSIM 0.7466

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.purchase-bill.rejected.webp" width="480" alt="mock hc ai.purchase-bill.rejected"></td>
<td><img src="app-captures/hc/ai.purchase-bill.rejected.webp" width="480" alt="app hc ai.purchase-bill.rejected"></td>
</tr>
</table>

## dark / payroll.pay-sheet

SSIM 0.7471

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.pay-sheet.webp" width="480" alt="mock dark payroll.pay-sheet"></td>
<td><img src="app-captures/dark/payroll.pay-sheet.webp" width="480" alt="app dark payroll.pay-sheet"></td>
</tr>
</table>

## dark / currencies.alter

SSIM 0.7474

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/currencies.alter.webp" width="480" alt="mock dark currencies.alter"></td>
<td><img src="app-captures/dark/currencies.alter.webp" width="480" alt="app dark currencies.alter"></td>
</tr>
</table>

## hc / payroll.salary-list

SSIM 0.7476

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.salary-list.webp" width="480" alt="mock hc payroll.salary-list"></td>
<td><img src="app-captures/hc/payroll.salary-list.webp" width="480" alt="app hc payroll.salary-list"></td>
</tr>
</table>

## hc / contra.validation-error

SSIM 0.7477

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/contra.validation-error.webp" width="480" alt="mock hc contra.validation-error"></td>
<td><img src="app-captures/hc/contra.validation-error.webp" width="480" alt="app hc contra.validation-error"></td>
</tr>
</table>

## hc / security.recovery-key

SSIM 0.7481

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.recovery-key.webp" width="480" alt="mock hc security.recovery-key"></td>
<td><img src="app-captures/hc/security.recovery-key.webp" width="480" alt="app hc security.recovery-key"></td>
</tr>
</table>

## light / balance-sheet.voucher-preclosed

SSIM 0.7482

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.voucher-preclosed.webp" width="480" alt="mock light balance-sheet.voucher-preclosed"></td>
<td><img src="app-captures/light/balance-sheet.voucher-preclosed.webp" width="480" alt="app light balance-sheet.voucher-preclosed"></td>
</tr>
</table>

## hc / backup.updates-none

SSIM 0.7482

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.updates-none.webp" width="480" alt="mock hc backup.updates-none"></td>
<td><img src="app-captures/hc/backup.updates-none.webp" width="480" alt="app hc backup.updates-none"></td>
</tr>
</table>

## hc / ai.purchase-bill.cloud-declined

SSIM 0.7482

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.purchase-bill.cloud-declined.webp" width="480" alt="mock hc ai.purchase-bill.cloud-declined"></td>
<td><img src="app-captures/hc/ai.purchase-bill.cloud-declined.webp" width="480" alt="app hc ai.purchase-bill.cloud-declined"></td>
</tr>
</table>

## light / stock-journal.multi-user

SSIM 0.7485

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.multi-user.webp" width="480" alt="mock light stock-journal.multi-user"></td>
<td><img src="app-captures/light/stock-journal.multi-user.webp" width="480" alt="app light stock-journal.multi-user"></td>
</tr>
</table>

## light / currencies.alter

SSIM 0.7487

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/currencies.alter.webp" width="480" alt="mock light currencies.alter"></td>
<td><img src="app-captures/light/currencies.alter.webp" width="480" alt="app light currencies.alter"></td>
</tr>
</table>

## dark / currencies.rates

SSIM 0.7489

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/currencies.rates.webp" width="480" alt="mock dark currencies.rates"></td>
<td><img src="app-captures/dark/currencies.rates.webp" width="480" alt="app dark currencies.rates"></td>
</tr>
</table>

## hc / audit.integrity

SSIM 0.7489

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/audit.integrity.webp" width="480" alt="mock hc audit.integrity"></td>
<td><img src="app-captures/hc/audit.integrity.webp" width="480" alt="app hc audit.integrity"></td>
</tr>
</table>

## dark / outstanding.loading

SSIM 0.7494

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/outstanding.loading.webp" width="480" alt="mock dark outstanding.loading"></td>
<td><img src="app-captures/dark/outstanding.loading.webp" width="480" alt="app dark outstanding.loading"></td>
</tr>
</table>

## hc / ai.ask.idle

SSIM 0.7495

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.ask.idle.webp" width="480" alt="mock hc ai.ask.idle"></td>
<td><img src="app-captures/hc/ai.ask.idle.webp" width="480" alt="app hc ai.ask.idle"></td>
</tr>
</table>

## light / stock-note.manual-override

SSIM 0.7497

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.manual-override.webp" width="480" alt="mock light stock-note.manual-override"></td>
<td><img src="app-captures/light/stock-note.manual-override.webp" width="480" alt="app light stock-note.manual-override"></td>
</tr>
</table>

## light / security.users

SSIM 0.7498

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.users.webp" width="480" alt="mock light security.users"></td>
<td><img src="app-captures/light/security.users.webp" width="480" alt="app light security.users"></td>
</tr>
</table>

## light / stock-journal.default

SSIM 0.7500

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-journal.default.webp" width="480" alt="mock light stock-journal.default"></td>
<td><img src="app-captures/light/stock-journal.default.webp" width="480" alt="app light stock-journal.default"></td>
</tr>
</table>

## dark / sales-invoice.create-item

SSIM 0.7500

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.create-item.webp" width="480" alt="mock dark sales-invoice.create-item"></td>
<td><img src="app-captures/dark/sales-invoice.create-item.webp" width="480" alt="app dark sales-invoice.create-item"></td>
</tr>
</table>

## light / currencies.rates

SSIM 0.7502

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/currencies.rates.webp" width="480" alt="mock light currencies.rates"></td>
<td><img src="app-captures/light/currencies.rates.webp" width="480" alt="app light currencies.rates"></td>
</tr>
</table>

## hc / payroll.pay-sheet

SSIM 0.7503

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.pay-sheet.webp" width="480" alt="mock hc payroll.pay-sheet"></td>
<td><img src="app-captures/hc/payroll.pay-sheet.webp" width="480" alt="app hc payroll.pay-sheet"></td>
</tr>
</table>

## dark / import.wizard-reconcile

SSIM 0.7504

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.wizard-reconcile.webp" width="480" alt="mock dark import.wizard-reconcile"></td>
<td><img src="app-captures/dark/import.wizard-reconcile.webp" width="480" alt="app dark import.wizard-reconcile"></td>
</tr>
</table>

## dark / purchase.reverse-charge-no-date

SSIM 0.7504

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/purchase.reverse-charge-no-date.webp" width="480" alt="mock dark purchase.reverse-charge-no-date"></td>
<td><img src="app-captures/dark/purchase.reverse-charge-no-date.webp" width="480" alt="app dark purchase.reverse-charge-no-date"></td>
</tr>
</table>

## dark / stock-summary.loading

SSIM 0.7509

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-summary.loading.webp" width="480" alt="mock dark stock-summary.loading"></td>
<td><img src="app-captures/dark/stock-summary.loading.webp" width="480" alt="app dark stock-summary.loading"></td>
</tr>
</table>

## hc / bank.import-error

SSIM 0.7510

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank.import-error.webp" width="480" alt="mock hc bank.import-error"></td>
<td><img src="app-captures/hc/bank.import-error.webp" width="480" alt="app hc bank.import-error"></td>
</tr>
</table>

## hc / payroll.process-dates

SSIM 0.7511

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.process-dates.webp" width="480" alt="mock hc payroll.process-dates"></td>
<td><img src="app-captures/hc/payroll.process-dates.webp" width="480" alt="app hc payroll.process-dates"></td>
</tr>
</table>

## hc / payroll.masters

SSIM 0.7511

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.masters.webp" width="480" alt="mock hc payroll.masters"></td>
<td><img src="app-captures/hc/payroll.masters.webp" width="480" alt="app hc payroll.masters"></td>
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

## dark / palette.commands

SSIM 0.7513

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/palette.commands.webp" width="480" alt="mock dark palette.commands"></td>
<td><img src="app-captures/dark/palette.commands.webp" width="480" alt="app dark palette.commands"></td>
</tr>
</table>

## light / gst.cmp08

SSIM 0.7514

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.cmp08.webp" width="480" alt="mock light gst.cmp08"></td>
<td><img src="app-captures/light/gst.cmp08.webp" width="480" alt="app light gst.cmp08"></td>
</tr>
</table>

## dark / stock-note.manual-override

SSIM 0.7515

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.manual-override.webp" width="480" alt="mock dark stock-note.manual-override"></td>
<td><img src="app-captures/dark/stock-note.manual-override.webp" width="480" alt="app dark stock-note.manual-override"></td>
</tr>
</table>

## dark / stock-note.preclose

SSIM 0.7517

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.preclose.webp" width="480" alt="mock dark stock-note.preclose"></td>
<td><img src="app-captures/dark/stock-note.preclose.webp" width="480" alt="app dark stock-note.preclose"></td>
</tr>
</table>

## light / sales-invoice.create-item

SSIM 0.7518

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.create-item.webp" width="480" alt="mock light sales-invoice.create-item"></td>
<td><img src="app-captures/light/sales-invoice.create-item.webp" width="480" alt="app light sales-invoice.create-item"></td>
</tr>
</table>

## light / order.alter

SSIM 0.7518

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/order.alter.webp" width="480" alt="mock light order.alter"></td>
<td><img src="app-captures/light/order.alter.webp" width="480" alt="app light order.alter"></td>
</tr>
</table>

## dark / currencies.new

SSIM 0.7519

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/currencies.new.webp" width="480" alt="mock dark currencies.new"></td>
<td><img src="app-captures/dark/currencies.new.webp" width="480" alt="app dark currencies.new"></td>
</tr>
</table>

## dark / security.encrypted

SSIM 0.7521

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.encrypted.webp" width="480" alt="mock dark security.encrypted"></td>
<td><img src="app-captures/dark/security.encrypted.webp" width="480" alt="app dark security.encrypted"></td>
</tr>
</table>

## hc / home.empty

SSIM 0.7521

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/home.empty.webp" width="480" alt="mock hc home.empty"></td>
<td><img src="app-captures/hc/home.empty.webp" width="480" alt="app hc home.empty"></td>
</tr>
</table>

## dark / payroll.voucher-alter

SSIM 0.7527

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.voucher-alter.webp" width="480" alt="mock dark payroll.voucher-alter"></td>
<td><img src="app-captures/dark/payroll.voucher-alter.webp" width="480" alt="app dark payroll.voucher-alter"></td>
</tr>
</table>

## light / currencies.default

SSIM 0.7527

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/currencies.default.webp" width="480" alt="mock light currencies.default"></td>
<td><img src="app-captures/light/currencies.default.webp" width="480" alt="app light currencies.default"></td>
</tr>
</table>

## light / gst.recon-explain-asking

SSIM 0.7529

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.recon-explain-asking.webp" width="480" alt="mock light gst.recon-explain-asking"></td>
<td><img src="app-captures/light/gst.recon-explain-asking.webp" width="480" alt="app light gst.recon-explain-asking"></td>
</tr>
</table>

## hc / currencies.adjust

SSIM 0.7529

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/currencies.adjust.webp" width="480" alt="mock hc currencies.adjust"></td>
<td><img src="app-captures/hc/currencies.adjust.webp" width="480" alt="app hc currencies.adjust"></td>
</tr>
</table>

## light / currencies.new

SSIM 0.7531

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/currencies.new.webp" width="480" alt="mock light currencies.new"></td>
<td><img src="app-captures/light/currencies.new.webp" width="480" alt="app light currencies.new"></td>
</tr>
</table>

## dark / stock-note.against-order

SSIM 0.7532

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.against-order.webp" width="480" alt="mock dark stock-note.against-order"></td>
<td><img src="app-captures/dark/stock-note.against-order.webp" width="480" alt="app dark stock-note.against-order"></td>
</tr>
</table>

## hc / currencies.bills

SSIM 0.7537

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/currencies.bills.webp" width="480" alt="mock hc currencies.bills"></td>
<td><img src="app-captures/hc/currencies.bills.webp" width="480" alt="app hc currencies.bills"></td>
</tr>
</table>

## light / stock-note.against-order

SSIM 0.7538

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.against-order.webp" width="480" alt="mock light stock-note.against-order"></td>
<td><img src="app-captures/light/stock-note.against-order.webp" width="480" alt="app light stock-note.against-order"></td>
</tr>
</table>

## dark / stock-note.rejection-in

SSIM 0.7544

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.rejection-in.webp" width="480" alt="mock dark stock-note.rejection-in"></td>
<td><img src="app-captures/dark/stock-note.rejection-in.webp" width="480" alt="app dark stock-note.rejection-in"></td>
</tr>
</table>

## light / journal.manual-override

SSIM 0.7548

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.manual-override.webp" width="480" alt="mock light journal.manual-override"></td>
<td><img src="app-captures/light/journal.manual-override.webp" width="480" alt="app light journal.manual-override"></td>
</tr>
</table>

## dark / currencies.default

SSIM 0.7549

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/currencies.default.webp" width="480" alt="mock dark currencies.default"></td>
<td><img src="app-captures/dark/currencies.default.webp" width="480" alt="app dark currencies.default"></td>
</tr>
</table>

## light / payroll.group-multi-create

SSIM 0.7550

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.group-multi-create.webp" width="480" alt="mock light payroll.group-multi-create"></td>
<td><img src="app-captures/light/payroll.group-multi-create.webp" width="480" alt="app light payroll.group-multi-create"></td>
</tr>
</table>

## light / stock-note.alter

SSIM 0.7551

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.alter.webp" width="480" alt="mock light stock-note.alter"></td>
<td><img src="app-captures/light/stock-note.alter.webp" width="480" alt="app light stock-note.alter"></td>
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

## dark / gst.cmp08

SSIM 0.7551

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.cmp08.webp" width="480" alt="mock dark gst.cmp08"></td>
<td><img src="app-captures/dark/gst.cmp08.webp" width="480" alt="app dark gst.cmp08"></td>
</tr>
</table>

## hc / masters.create-ledger

SSIM 0.7558

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.create-ledger.webp" width="480" alt="mock hc masters.create-ledger"></td>
<td><img src="app-captures/hc/masters.create-ledger.webp" width="480" alt="app hc masters.create-ledger"></td>
</tr>
</table>

## light / import.wizard-reconcile

SSIM 0.7561

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.wizard-reconcile.webp" width="480" alt="mock light import.wizard-reconcile"></td>
<td><img src="app-captures/light/import.wizard-reconcile.webp" width="480" alt="app light import.wizard-reconcile"></td>
</tr>
</table>

## light / stock-note.rejection-in

SSIM 0.7561

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.rejection-in.webp" width="480" alt="mock light stock-note.rejection-in"></td>
<td><img src="app-captures/light/stock-note.rejection-in.webp" width="480" alt="app light stock-note.rejection-in"></td>
</tr>
</table>

## light / payroll.voucher-alter

SSIM 0.7561

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.voucher-alter.webp" width="480" alt="mock light payroll.voucher-alter"></td>
<td><img src="app-captures/light/payroll.voucher-alter.webp" width="480" alt="app light payroll.voucher-alter"></td>
</tr>
</table>

## dark / payroll.group-multi-create

SSIM 0.7566

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.group-multi-create.webp" width="480" alt="mock dark payroll.group-multi-create"></td>
<td><img src="app-captures/dark/payroll.group-multi-create.webp" width="480" alt="app dark payroll.group-multi-create"></td>
</tr>
</table>

## light / contra.forex

SSIM 0.7570

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/contra.forex.webp" width="480" alt="mock light contra.forex"></td>
<td><img src="app-captures/light/contra.forex.webp" width="480" alt="app light contra.forex"></td>
</tr>
</table>

## light / credit-note.default

SSIM 0.7571

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/credit-note.default.webp" width="480" alt="mock light credit-note.default"></td>
<td><img src="app-captures/light/credit-note.default.webp" width="480" alt="app light credit-note.default"></td>
</tr>
</table>

## hc / import.wizard-file-chosen

SSIM 0.7571

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.wizard-file-chosen.webp" width="480" alt="mock hc import.wizard-file-chosen"></td>
<td><img src="app-captures/hc/import.wizard-file-chosen.webp" width="480" alt="app hc import.wizard-file-chosen"></td>
</tr>
</table>

## light / ai.ask.unsupported

SSIM 0.7573

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.ask.unsupported.webp" width="480" alt="mock light ai.ask.unsupported"></td>
<td><img src="app-captures/light/ai.ask.unsupported.webp" width="480" alt="app light ai.ask.unsupported"></td>
</tr>
</table>

## light / stock-note.preclose

SSIM 0.7574

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.preclose.webp" width="480" alt="mock light stock-note.preclose"></td>
<td><img src="app-captures/light/stock-note.preclose.webp" width="480" alt="app light stock-note.preclose"></td>
</tr>
</table>

## hc / import.wizard-pulled

SSIM 0.7575

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.wizard-pulled.webp" width="480" alt="mock hc import.wizard-pulled"></td>
<td><img src="app-captures/hc/import.wizard-pulled.webp" width="480" alt="app hc import.wizard-pulled"></td>
</tr>
</table>

## light / gst-registrations.refused

SSIM 0.7577

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst-registrations.refused.webp" width="480" alt="mock light gst-registrations.refused"></td>
<td><img src="app-captures/light/gst-registrations.refused.webp" width="480" alt="app light gst-registrations.refused"></td>
</tr>
</table>

## hc / tds.outstandings

SSIM 0.7578

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.outstandings.webp" width="480" alt="mock hc tds.outstandings"></td>
<td><img src="app-captures/hc/tds.outstandings.webp" width="480" alt="app hc tds.outstandings"></td>
</tr>
</table>

## dark / gst.recon-explain-asking

SSIM 0.7580

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.recon-explain-asking.webp" width="480" alt="mock dark gst.recon-explain-asking"></td>
<td><img src="app-captures/dark/gst.recon-explain-asking.webp" width="480" alt="app dark gst.recon-explain-asking"></td>
</tr>
</table>

## dark / order.alter

SSIM 0.7581

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/order.alter.webp" width="480" alt="mock dark order.alter"></td>
<td><img src="app-captures/dark/order.alter.webp" width="480" alt="app dark order.alter"></td>
</tr>
</table>

## light / purchase.reverse-charge-f12-no

SSIM 0.7583

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/purchase.reverse-charge-f12-no.webp" width="480" alt="mock light purchase.reverse-charge-f12-no"></td>
<td><img src="app-captures/light/purchase.reverse-charge-f12-no.webp" width="480" alt="app light purchase.reverse-charge-f12-no"></td>
</tr>
</table>

## dark / security.users

SSIM 0.7585

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.users.webp" width="480" alt="mock dark security.users"></td>
<td><img src="app-captures/dark/security.users.webp" width="480" alt="app dark security.users"></td>
</tr>
</table>

## dark / stock-journal.multi-user

SSIM 0.7586

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.multi-user.webp" width="480" alt="mock dark stock-journal.multi-user"></td>
<td><img src="app-captures/dark/stock-journal.multi-user.webp" width="480" alt="app dark stock-journal.multi-user"></td>
</tr>
</table>

## dark / masters.overseas-party

SSIM 0.7590

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.overseas-party.webp" width="480" alt="mock dark masters.overseas-party"></td>
<td><img src="app-captures/dark/masters.overseas-party.webp" width="480" alt="app dark masters.overseas-party"></td>
</tr>
</table>

## light / stock-note.validation-error

SSIM 0.7591

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.validation-error.webp" width="480" alt="mock light stock-note.validation-error"></td>
<td><img src="app-captures/light/stock-note.validation-error.webp" width="480" alt="app light stock-note.validation-error"></td>
</tr>
</table>

## dark / tds.challan-book-entry

SSIM 0.7593

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.challan-book-entry.webp" width="480" alt="mock dark tds.challan-book-entry"></td>
<td><img src="app-captures/dark/tds.challan-book-entry.webp" width="480" alt="app dark tds.challan-book-entry"></td>
</tr>
</table>

## dark / stock-journal.default

SSIM 0.7601

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-journal.default.webp" width="480" alt="mock dark stock-journal.default"></td>
<td><img src="app-captures/dark/stock-journal.default.webp" width="480" alt="app dark stock-journal.default"></td>
</tr>
</table>

## dark / stock-note.alter

SSIM 0.7603

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.alter.webp" width="480" alt="mock dark stock-note.alter"></td>
<td><img src="app-captures/dark/stock-note.alter.webp" width="480" alt="app dark stock-note.alter"></td>
</tr>
</table>

## hc / cost-centres.default

SSIM 0.7607

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cost-centres.default.webp" width="480" alt="mock hc cost-centres.default"></td>
<td><img src="app-captures/hc/cost-centres.default.webp" width="480" alt="app hc cost-centres.default"></td>
</tr>
</table>

## dark / tds.challan-reconcile

SSIM 0.7608

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.challan-reconcile.webp" width="480" alt="mock dark tds.challan-reconcile"></td>
<td><img src="app-captures/dark/tds.challan-reconcile.webp" width="480" alt="app dark tds.challan-reconcile"></td>
</tr>
</table>

## dark / gst-registrations.refused

SSIM 0.7608

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst-registrations.refused.webp" width="480" alt="mock dark gst-registrations.refused"></td>
<td><img src="app-captures/dark/gst-registrations.refused.webp" width="480" alt="app dark gst-registrations.refused"></td>
</tr>
</table>

## light / journal.print-preview

SSIM 0.7609

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.print-preview.webp" width="480" alt="mock light journal.print-preview"></td>
<td><img src="app-captures/light/journal.print-preview.webp" width="480" alt="app light journal.print-preview"></td>
</tr>
</table>

## hc / ai.quick-entry.idle

SSIM 0.7611

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.quick-entry.idle.webp" width="480" alt="mock hc ai.quick-entry.idle"></td>
<td><img src="app-captures/hc/ai.quick-entry.idle.webp" width="480" alt="app hc ai.quick-entry.idle"></td>
</tr>
</table>

## light / stock-note.order-nos

SSIM 0.7611

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.order-nos.webp" width="480" alt="mock light stock-note.order-nos"></td>
<td><img src="app-captures/light/stock-note.order-nos.webp" width="480" alt="app light stock-note.order-nos"></td>
</tr>
</table>

## light / debit-note.default

SSIM 0.7612

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/debit-note.default.webp" width="480" alt="mock light debit-note.default"></td>
<td><img src="app-captures/light/debit-note.default.webp" width="480" alt="app light debit-note.default"></td>
</tr>
</table>

## light / day-book.default

SSIM 0.7614

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/day-book.default.webp" width="480" alt="mock light day-book.default"></td>
<td><img src="app-captures/light/day-book.default.webp" width="480" alt="app light day-book.default"></td>
</tr>
</table>

## dark / stock-note.validation-error

SSIM 0.7618

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.validation-error.webp" width="480" alt="mock dark stock-note.validation-error"></td>
<td><img src="app-captures/dark/stock-note.validation-error.webp" width="480" alt="app dark stock-note.validation-error"></td>
</tr>
</table>

## dark / currencies.ledger

SSIM 0.7618

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/currencies.ledger.webp" width="480" alt="mock dark currencies.ledger"></td>
<td><img src="app-captures/dark/currencies.ledger.webp" width="480" alt="app dark currencies.ledger"></td>
</tr>
</table>

## light / ai.purchase-bill.rejected

SSIM 0.7620

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.purchase-bill.rejected.webp" width="480" alt="mock light ai.purchase-bill.rejected"></td>
<td><img src="app-captures/light/ai.purchase-bill.rejected.webp" width="480" alt="app light ai.purchase-bill.rejected"></td>
</tr>
</table>

## dark / journal.manual-override

SSIM 0.7620

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.manual-override.webp" width="480" alt="mock dark journal.manual-override"></td>
<td><img src="app-captures/dark/journal.manual-override.webp" width="480" alt="app dark journal.manual-override"></td>
</tr>
</table>

## dark / credit-note.default

SSIM 0.7623

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/credit-note.default.webp" width="480" alt="mock dark credit-note.default"></td>
<td><img src="app-captures/dark/credit-note.default.webp" width="480" alt="app dark credit-note.default"></td>
</tr>
</table>

## dark / payroll.pick-month

SSIM 0.7624

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.pick-month.webp" width="480" alt="mock dark payroll.pick-month"></td>
<td><img src="app-captures/dark/payroll.pick-month.webp" width="480" alt="app dark payroll.pick-month"></td>
</tr>
</table>

## hc / payroll.type-create

SSIM 0.7629

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.type-create.webp" width="480" alt="mock hc payroll.type-create"></td>
<td><img src="app-captures/hc/payroll.type-create.webp" width="480" alt="app hc payroll.type-create"></td>
</tr>
</table>

## light / currencies.ledger

SSIM 0.7630

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/currencies.ledger.webp" width="480" alt="mock light currencies.ledger"></td>
<td><img src="app-captures/light/currencies.ledger.webp" width="480" alt="app light currencies.ledger"></td>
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

## hc / gst-registrations.one

SSIM 0.7638

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst-registrations.one.webp" width="480" alt="mock hc gst-registrations.one"></td>
<td><img src="app-captures/hc/gst-registrations.one.webp" width="480" alt="app hc gst-registrations.one"></td>
</tr>
</table>

## dark / masters.deemed-export-sales-ledger

SSIM 0.7639

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.deemed-export-sales-ledger.webp" width="480" alt="mock dark masters.deemed-export-sales-ledger"></td>
<td><img src="app-captures/dark/masters.deemed-export-sales-ledger.webp" width="480" alt="app dark masters.deemed-export-sales-ledger"></td>
</tr>
</table>

## hc / company.loading

SSIM 0.7639

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/company.loading.webp" width="480" alt="mock hc company.loading"></td>
<td><img src="app-captures/hc/company.loading.webp" width="480" alt="app hc company.loading"></td>
</tr>
</table>

## light / stock-note.receipt-note

SSIM 0.7641

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.receipt-note.webp" width="480" alt="mock light stock-note.receipt-note"></td>
<td><img src="app-captures/light/stock-note.receipt-note.webp" width="480" alt="app light stock-note.receipt-note"></td>
</tr>
</table>

## hc / godown-summary.default

SSIM 0.7641

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/godown-summary.default.webp" width="480" alt="mock hc godown-summary.default"></td>
<td><img src="app-captures/hc/godown-summary.default.webp" width="480" alt="app hc godown-summary.default"></td>
</tr>
</table>

## light / order.validation-error

SSIM 0.7642

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/order.validation-error.webp" width="480" alt="mock light order.validation-error"></td>
<td><img src="app-captures/light/order.validation-error.webp" width="480" alt="app light order.validation-error"></td>
</tr>
</table>

## hc / masters.gstin-error

SSIM 0.7642

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.gstin-error.webp" width="480" alt="mock hc masters.gstin-error"></td>
<td><img src="app-captures/hc/masters.gstin-error.webp" width="480" alt="app hc masters.gstin-error"></td>
</tr>
</table>

## dark / tds.challans

SSIM 0.7643

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.challans.webp" width="480" alt="mock dark tds.challans"></td>
<td><img src="app-captures/dark/tds.challans.webp" width="480" alt="app dark tds.challans"></td>
</tr>
</table>

## light / payroll.pick-month

SSIM 0.7643

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.pick-month.webp" width="480" alt="mock light payroll.pick-month"></td>
<td><img src="app-captures/light/payroll.pick-month.webp" width="480" alt="app light payroll.pick-month"></td>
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

## hc / payroll.unit-create

SSIM 0.7644

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.unit-create.webp" width="480" alt="mock hc payroll.unit-create"></td>
<td><img src="app-captures/hc/payroll.unit-create.webp" width="480" alt="app hc payroll.unit-create"></td>
</tr>
</table>

## hc / tds.not-enabled

SSIM 0.7644

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/tds.not-enabled.webp" width="480" alt="mock hc tds.not-enabled"></td>
<td><img src="app-captures/hc/tds.not-enabled.webp" width="480" alt="app hc tds.not-enabled"></td>
</tr>
</table>

## dark / purchase.reverse-charge-f12-no

SSIM 0.7645

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/purchase.reverse-charge-f12-no.webp" width="480" alt="mock dark purchase.reverse-charge-f12-no"></td>
<td><img src="app-captures/dark/purchase.reverse-charge-f12-no.webp" width="480" alt="app dark purchase.reverse-charge-f12-no"></td>
</tr>
</table>

## light / order.purchase-order

SSIM 0.7646

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/order.purchase-order.webp" width="480" alt="mock light order.purchase-order"></td>
<td><img src="app-captures/light/order.purchase-order.webp" width="480" alt="app light order.purchase-order"></td>
</tr>
</table>

## dark / stock-note.receipt-note

SSIM 0.7646

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.receipt-note.webp" width="480" alt="mock dark stock-note.receipt-note"></td>
<td><img src="app-captures/dark/stock-note.receipt-note.webp" width="480" alt="app dark stock-note.receipt-note"></td>
</tr>
</table>

## hc / forex.ledger

SSIM 0.7647

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/forex.ledger.webp" width="480" alt="mock hc forex.ledger"></td>
<td><img src="app-captures/hc/forex.ledger.webp" width="480" alt="app hc forex.ledger"></td>
</tr>
</table>

## light / tds.challan-book-entry

SSIM 0.7648

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.challan-book-entry.webp" width="480" alt="mock light tds.challan-book-entry"></td>
<td><img src="app-captures/light/tds.challan-book-entry.webp" width="480" alt="app light tds.challan-book-entry"></td>
</tr>
</table>

## light / ai.purchase-bill.cloud-declined

SSIM 0.7648

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.purchase-bill.cloud-declined.webp" width="480" alt="mock light ai.purchase-bill.cloud-declined"></td>
<td><img src="app-captures/light/ai.purchase-bill.cloud-declined.webp" width="480" alt="app light ai.purchase-bill.cloud-declined"></td>
</tr>
</table>

## dark / order.purchase-order

SSIM 0.7651

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/order.purchase-order.webp" width="480" alt="mock dark order.purchase-order"></td>
<td><img src="app-captures/dark/order.purchase-order.webp" width="480" alt="app dark order.purchase-order"></td>
</tr>
</table>

## dark / stock-note.order-nos

SSIM 0.7651

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.order-nos.webp" width="480" alt="mock dark stock-note.order-nos"></td>
<td><img src="app-captures/dark/stock-note.order-nos.webp" width="480" alt="app dark stock-note.order-nos"></td>
</tr>
</table>

## hc / setup.company-state-list

SSIM 0.7655

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.company-state-list.webp" width="480" alt="mock hc setup.company-state-list"></td>
<td><img src="app-captures/hc/setup.company-state-list.webp" width="480" alt="app hc setup.company-state-list"></td>
</tr>
</table>

## light / price-list.new-level

SSIM 0.7656

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/price-list.new-level.webp" width="480" alt="mock light price-list.new-level"></td>
<td><img src="app-captures/light/price-list.new-level.webp" width="480" alt="app light price-list.new-level"></td>
</tr>
</table>

## light / order.sales-order

SSIM 0.7657

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/order.sales-order.webp" width="480" alt="mock light order.sales-order"></td>
<td><img src="app-captures/light/order.sales-order.webp" width="480" alt="app light order.sales-order"></td>
</tr>
</table>

## hc / budget-variance.default

SSIM 0.7659

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budget-variance.default.webp" width="480" alt="mock hc budget-variance.default"></td>
<td><img src="app-captures/hc/budget-variance.default.webp" width="480" alt="app hc budget-variance.default"></td>
</tr>
</table>

## dark / stock-note.multi-user

SSIM 0.7660

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.multi-user.webp" width="480" alt="mock dark stock-note.multi-user"></td>
<td><img src="app-captures/dark/stock-note.multi-user.webp" width="480" alt="app dark stock-note.multi-user"></td>
</tr>
</table>

## dark / order.sales-order

SSIM 0.7662

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/order.sales-order.webp" width="480" alt="mock dark order.sales-order"></td>
<td><img src="app-captures/dark/order.sales-order.webp" width="480" alt="app dark order.sales-order"></td>
</tr>
</table>

## light / payment.account-list

SSIM 0.7663

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.account-list.webp" width="480" alt="mock light payment.account-list"></td>
<td><img src="app-captures/light/payment.account-list.webp" width="480" alt="app light payment.account-list"></td>
</tr>
</table>

## dark / order.validation-error

SSIM 0.7664

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/order.validation-error.webp" width="480" alt="mock dark order.validation-error"></td>
<td><img src="app-captures/dark/order.validation-error.webp" width="480" alt="app dark order.validation-error"></td>
</tr>
</table>

## light / ai.quick-entry.not-installed

SSIM 0.7665

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.quick-entry.not-installed.webp" width="480" alt="mock light ai.quick-entry.not-installed"></td>
<td><img src="app-captures/light/ai.quick-entry.not-installed.webp" width="480" alt="app light ai.quick-entry.not-installed"></td>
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

## dark / contra.forex

SSIM 0.7666

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/contra.forex.webp" width="480" alt="mock dark contra.forex"></td>
<td><img src="app-captures/dark/contra.forex.webp" width="480" alt="app dark contra.forex"></td>
</tr>
</table>

## light / stock-note.multi-user

SSIM 0.7667

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.multi-user.webp" width="480" alt="mock light stock-note.multi-user"></td>
<td><img src="app-captures/light/stock-note.multi-user.webp" width="480" alt="app light stock-note.multi-user"></td>
</tr>
</table>

## light / masters.overseas-party

SSIM 0.7669

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.overseas-party.webp" width="480" alt="mock light masters.overseas-party"></td>
<td><img src="app-captures/light/masters.overseas-party.webp" width="480" alt="app light masters.overseas-party"></td>
</tr>
</table>

## light / cheque-book.layout-form

SSIM 0.7669

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cheque-book.layout-form.webp" width="480" alt="mock light cheque-book.layout-form"></td>
<td><img src="app-captures/light/cheque-book.layout-form.webp" width="480" alt="app light cheque-book.layout-form"></td>
</tr>
</table>

## dark / debit-note.default

SSIM 0.7671

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/debit-note.default.webp" width="480" alt="mock dark debit-note.default"></td>
<td><img src="app-captures/dark/debit-note.default.webp" width="480" alt="app dark debit-note.default"></td>
</tr>
</table>

## light / contra.alter-forex

SSIM 0.7672

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/contra.alter-forex.webp" width="480" alt="mock light contra.alter-forex"></td>
<td><img src="app-captures/light/contra.alter-forex.webp" width="480" alt="app light contra.alter-forex"></td>
</tr>
</table>

## dark / stock-note.rejection-out

SSIM 0.7672

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.rejection-out.webp" width="480" alt="mock dark stock-note.rejection-out"></td>
<td><img src="app-captures/dark/stock-note.rejection-out.webp" width="480" alt="app dark stock-note.rejection-out"></td>
</tr>
</table>

## dark / contra.alter-forex

SSIM 0.7673

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/contra.alter-forex.webp" width="480" alt="mock dark contra.alter-forex"></td>
<td><img src="app-captures/dark/contra.alter-forex.webp" width="480" alt="app dark contra.alter-forex"></td>
</tr>
</table>

## light / payroll.employee-list

SSIM 0.7674

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.employee-list.webp" width="480" alt="mock light payroll.employee-list"></td>
<td><img src="app-captures/light/payroll.employee-list.webp" width="480" alt="app light payroll.employee-list"></td>
</tr>
</table>

## light / journal.number-taken

SSIM 0.7674

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.number-taken.webp" width="480" alt="mock light journal.number-taken"></td>
<td><img src="app-captures/light/journal.number-taken.webp" width="480" alt="app light journal.number-taken"></td>
</tr>
</table>

## dark / masters.ledger-detail

SSIM 0.7675

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.ledger-detail.webp" width="480" alt="mock dark masters.ledger-detail"></td>
<td><img src="app-captures/dark/masters.ledger-detail.webp" width="480" alt="app dark masters.ledger-detail"></td>
</tr>
</table>

## dark / stock-note.delivery-note

SSIM 0.7675

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.delivery-note.webp" width="480" alt="mock dark stock-note.delivery-note"></td>
<td><img src="app-captures/dark/stock-note.delivery-note.webp" width="480" alt="app dark stock-note.delivery-note"></td>
</tr>
</table>

## hc / stock-note.batch-new

SSIM 0.7676

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/stock-note.batch-new.webp" width="480" alt="mock hc stock-note.batch-new"></td>
<td><img src="app-captures/hc/stock-note.batch-new.webp" width="480" alt="app hc stock-note.batch-new"></td>
</tr>
</table>

## hc / purchase.no-gst

SSIM 0.7676

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/purchase.no-gst.webp" width="480" alt="mock hc purchase.no-gst"></td>
<td><img src="app-captures/hc/purchase.no-gst.webp" width="480" alt="app hc purchase.no-gst"></td>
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

## light / stock-note.rejection-out

SSIM 0.7677

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.rejection-out.webp" width="480" alt="mock light stock-note.rejection-out"></td>
<td><img src="app-captures/light/stock-note.rejection-out.webp" width="480" alt="app light stock-note.rejection-out"></td>
</tr>
</table>

## light / physical-stock.batch

SSIM 0.7677

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/physical-stock.batch.webp" width="480" alt="mock light physical-stock.batch"></td>
<td><img src="app-captures/light/physical-stock.batch.webp" width="480" alt="app light physical-stock.batch"></td>
</tr>
</table>

## light / tds.role

SSIM 0.7679

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.role.webp" width="480" alt="mock light tds.role"></td>
<td><img src="app-captures/light/tds.role.webp" width="480" alt="app light tds.role"></td>
</tr>
</table>

## light / stock-note.delivery-note

SSIM 0.7681

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.delivery-note.webp" width="480" alt="mock light stock-note.delivery-note"></td>
<td><img src="app-captures/light/stock-note.delivery-note.webp" width="480" alt="app light stock-note.delivery-note"></td>
</tr>
</table>

## hc / physical-stock.multi-user

SSIM 0.7681

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/physical-stock.multi-user.webp" width="480" alt="mock hc physical-stock.multi-user"></td>
<td><img src="app-captures/hc/physical-stock.multi-user.webp" width="480" alt="app hc physical-stock.multi-user"></td>
</tr>
</table>

## light / day-book.cancel-question

SSIM 0.7681

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/day-book.cancel-question.webp" width="480" alt="mock light day-book.cancel-question"></td>
<td><img src="app-captures/light/day-book.cancel-question.webp" width="480" alt="app light day-book.cancel-question"></td>
</tr>
</table>

## dark / balance-sheet.ledger-quarterly-configure

SSIM 0.7682

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-quarterly-configure.webp" width="480" alt="mock dark balance-sheet.ledger-quarterly-configure"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-quarterly-configure.webp" width="480" alt="app dark balance-sheet.ledger-quarterly-configure"></td>
</tr>
</table>

## hc / cheque-book.range-form

SSIM 0.7683

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cheque-book.range-form.webp" width="480" alt="mock hc cheque-book.range-form"></td>
<td><img src="app-captures/hc/cheque-book.range-form.webp" width="480" alt="app hc cheque-book.range-form"></td>
</tr>
</table>

## dark / tds.loading

SSIM 0.7686

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.loading.webp" width="480" alt="mock dark tds.loading"></td>
<td><img src="app-captures/dark/tds.loading.webp" width="480" alt="app dark tds.loading"></td>
</tr>
</table>

## dark / payroll.employee-list

SSIM 0.7686

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.employee-list.webp" width="480" alt="mock dark payroll.employee-list"></td>
<td><img src="app-captures/dark/payroll.employee-list.webp" width="480" alt="app dark payroll.employee-list"></td>
</tr>
</table>

## light / stock-note.batch

SSIM 0.7690

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.batch.webp" width="480" alt="mock light stock-note.batch"></td>
<td><img src="app-captures/light/stock-note.batch.webp" width="480" alt="app light stock-note.batch"></td>
</tr>
</table>

## dark / currencies.voucher-class

SSIM 0.7692

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/currencies.voucher-class.webp" width="480" alt="mock dark currencies.voucher-class"></td>
<td><img src="app-captures/dark/currencies.voucher-class.webp" width="480" alt="app dark currencies.voucher-class"></td>
</tr>
</table>

## light / tds.challan-reconcile

SSIM 0.7693

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.challan-reconcile.webp" width="480" alt="mock light tds.challan-reconcile"></td>
<td><img src="app-captures/light/tds.challan-reconcile.webp" width="480" alt="app light tds.challan-reconcile"></td>
</tr>
</table>

## hc / physical-stock.default

SSIM 0.7696

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/physical-stock.default.webp" width="480" alt="mock hc physical-stock.default"></td>
<td><img src="app-captures/hc/physical-stock.default.webp" width="480" alt="app hc physical-stock.default"></td>
</tr>
</table>

## dark / payroll.attendance

SSIM 0.7700

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.attendance.webp" width="480" alt="mock dark payroll.attendance"></td>
<td><img src="app-captures/dark/payroll.attendance.webp" width="480" alt="app dark payroll.attendance"></td>
</tr>
</table>

## dark / payroll.attendance-list

SSIM 0.7700

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.attendance-list.webp" width="480" alt="mock dark payroll.attendance-list"></td>
<td><img src="app-captures/dark/payroll.attendance-list.webp" width="480" alt="app dark payroll.attendance-list"></td>
</tr>
</table>

## light / payroll.attendance

SSIM 0.7701

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.attendance.webp" width="480" alt="mock light payroll.attendance"></td>
<td><img src="app-captures/light/payroll.attendance.webp" width="480" alt="app light payroll.attendance"></td>
</tr>
</table>

## light / payroll.attendance-list

SSIM 0.7701

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.attendance-list.webp" width="480" alt="mock light payroll.attendance-list"></td>
<td><img src="app-captures/light/payroll.attendance-list.webp" width="480" alt="app light payroll.attendance-list"></td>
</tr>
</table>

## dark / masters.rcm-service-ledger

SSIM 0.7703

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.rcm-service-ledger.webp" width="480" alt="mock dark masters.rcm-service-ledger"></td>
<td><img src="app-captures/dark/masters.rcm-service-ledger.webp" width="480" alt="app dark masters.rcm-service-ledger"></td>
</tr>
</table>

## light / currencies.voucher-class

SSIM 0.7712

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/currencies.voucher-class.webp" width="480" alt="mock light currencies.voucher-class"></td>
<td><img src="app-captures/light/currencies.voucher-class.webp" width="480" alt="app light currencies.voucher-class"></td>
</tr>
</table>

## light / masters.deemed-export-sales-ledger

SSIM 0.7712

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.deemed-export-sales-ledger.webp" width="480" alt="mock light masters.deemed-export-sales-ledger"></td>
<td><img src="app-captures/light/masters.deemed-export-sales-ledger.webp" width="480" alt="app light masters.deemed-export-sales-ledger"></td>
</tr>
</table>

## dark / masters.export-sales-ledger

SSIM 0.7712

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.export-sales-ledger.webp" width="480" alt="mock dark masters.export-sales-ledger"></td>
<td><img src="app-captures/dark/masters.export-sales-ledger.webp" width="480" alt="app dark masters.export-sales-ledger"></td>
</tr>
</table>

## dark / day-book.default

SSIM 0.7715

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/day-book.default.webp" width="480" alt="mock dark day-book.default"></td>
<td><img src="app-captures/dark/day-book.default.webp" width="480" alt="app dark day-book.default"></td>
</tr>
</table>

## hc / masters.create-item-batches

SSIM 0.7719

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.create-item-batches.webp" width="480" alt="mock hc masters.create-item-batches"></td>
<td><img src="app-captures/hc/masters.create-item-batches.webp" width="480" alt="app hc masters.create-item-batches"></td>
</tr>
</table>

## light / contra.default

SSIM 0.7720

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/contra.default.webp" width="480" alt="mock light contra.default"></td>
<td><img src="app-captures/light/contra.default.webp" width="480" alt="app light contra.default"></td>
</tr>
</table>

## dark / stock-note.batch

SSIM 0.7720

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.batch.webp" width="480" alt="mock dark stock-note.batch"></td>
<td><img src="app-captures/dark/stock-note.batch.webp" width="480" alt="app dark stock-note.batch"></td>
</tr>
</table>

## dark / cheque-book.layout-form

SSIM 0.7720

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cheque-book.layout-form.webp" width="480" alt="mock dark cheque-book.layout-form"></td>
<td><img src="app-captures/dark/cheque-book.layout-form.webp" width="480" alt="app dark cheque-book.layout-form"></td>
</tr>
</table>

## light / payroll.attendance-autofill

SSIM 0.7724

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.attendance-autofill.webp" width="480" alt="mock light payroll.attendance-autofill"></td>
<td><img src="app-captures/light/payroll.attendance-autofill.webp" width="480" alt="app light payroll.attendance-autofill"></td>
</tr>
</table>

## light / cheque-book.printed

SSIM 0.7725

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cheque-book.printed.webp" width="480" alt="mock light cheque-book.printed"></td>
<td><img src="app-captures/light/cheque-book.printed.webp" width="480" alt="app light cheque-book.printed"></td>
</tr>
</table>

## light / journal.validation-error

SSIM 0.7727

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.validation-error.webp" width="480" alt="mock light journal.validation-error"></td>
<td><img src="app-captures/light/journal.validation-error.webp" width="480" alt="app light journal.validation-error"></td>
</tr>
</table>

## light / ai.ask.failed

SSIM 0.7728

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.ask.failed.webp" width="480" alt="mock light ai.ask.failed"></td>
<td><img src="app-captures/light/ai.ask.failed.webp" width="480" alt="app light ai.ask.failed"></td>
</tr>
</table>

## dark / payment.account-list

SSIM 0.7728

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payment.account-list.webp" width="480" alt="mock dark payment.account-list"></td>
<td><img src="app-captures/dark/payment.account-list.webp" width="480" alt="app dark payment.account-list"></td>
</tr>
</table>

## dark / payroll.process-dates

SSIM 0.7731

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.process-dates.webp" width="480" alt="mock dark payroll.process-dates"></td>
<td><img src="app-captures/dark/payroll.process-dates.webp" width="480" alt="app dark payroll.process-dates"></td>
</tr>
</table>

## dark / price-list.new-level

SSIM 0.7733

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/price-list.new-level.webp" width="480" alt="mock dark price-list.new-level"></td>
<td><img src="app-captures/dark/price-list.new-level.webp" width="480" alt="app dark price-list.new-level"></td>
</tr>
</table>

## dark / balance-sheet.ledger-quarterly-total

SSIM 0.7734

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-quarterly-total.webp" width="480" alt="mock dark balance-sheet.ledger-quarterly-total"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-quarterly-total.webp" width="480" alt="app dark balance-sheet.ledger-quarterly-total"></td>
</tr>
</table>

## hc / budgets.line-form

SSIM 0.7740

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budgets.line-form.webp" width="480" alt="mock hc budgets.line-form"></td>
<td><img src="app-captures/hc/budgets.line-form.webp" width="480" alt="app hc budgets.line-form"></td>
</tr>
</table>

## hc / forex.vouchers

SSIM 0.7740

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/forex.vouchers.webp" width="480" alt="mock hc forex.vouchers"></td>
<td><img src="app-captures/hc/forex.vouchers.webp" width="480" alt="app hc forex.vouchers"></td>
</tr>
</table>

## light / journal.save-ask

SSIM 0.7740

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.save-ask.webp" width="480" alt="mock light journal.save-ask"></td>
<td><img src="app-captures/light/journal.save-ask.webp" width="480" alt="app light journal.save-ask"></td>
</tr>
</table>

## hc / setup.features

SSIM 0.7742

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.features.webp" width="480" alt="mock hc setup.features"></td>
<td><img src="app-captures/hc/setup.features.webp" width="480" alt="app hc setup.features"></td>
</tr>
</table>

## light / hi.payment.account-list

SSIM 0.7743

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.payment.account-list.webp" width="480" alt="mock light hi.payment.account-list"></td>
<td><img src="app-captures/light/hi.payment.account-list.webp" width="480" alt="app light hi.payment.account-list"></td>
</tr>
</table>

## light / payroll.process-dates

SSIM 0.7743

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.process-dates.webp" width="480" alt="mock light payroll.process-dates"></td>
<td><img src="app-captures/light/payroll.process-dates.webp" width="480" alt="app light payroll.process-dates"></td>
</tr>
</table>

## dark / physical-stock.batch

SSIM 0.7746

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/physical-stock.batch.webp" width="480" alt="mock dark physical-stock.batch"></td>
<td><img src="app-captures/dark/physical-stock.batch.webp" width="480" alt="app dark physical-stock.batch"></td>
</tr>
</table>

## dark / journal.number-taken

SSIM 0.7748

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.number-taken.webp" width="480" alt="mock dark journal.number-taken"></td>
<td><img src="app-captures/dark/journal.number-taken.webp" width="480" alt="app dark journal.number-taken"></td>
</tr>
</table>

## dark / cheque-book.printed

SSIM 0.7749

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cheque-book.printed.webp" width="480" alt="mock dark cheque-book.printed"></td>
<td><img src="app-captures/dark/cheque-book.printed.webp" width="480" alt="app dark cheque-book.printed"></td>
</tr>
</table>

## dark / balance-sheet.ledger-quarterly

SSIM 0.7749

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/balance-sheet.ledger-quarterly.webp" width="480" alt="mock dark balance-sheet.ledger-quarterly"></td>
<td><img src="app-captures/dark/balance-sheet.ledger-quarterly.webp" width="480" alt="app dark balance-sheet.ledger-quarterly"></td>
</tr>
</table>

## hc / payroll.employee-under-create

SSIM 0.7749

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.employee-under-create.webp" width="480" alt="mock hc payroll.employee-under-create"></td>
<td><img src="app-captures/hc/payroll.employee-under-create.webp" width="480" alt="app hc payroll.employee-under-create"></td>
</tr>
</table>

## hc / payroll.group-create

SSIM 0.7751

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.group-create.webp" width="480" alt="mock hc payroll.group-create"></td>
<td><img src="app-captures/hc/payroll.group-create.webp" width="480" alt="app hc payroll.group-create"></td>
</tr>
</table>

## dark / payroll.attendance-autofill

SSIM 0.7752

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.attendance-autofill.webp" width="480" alt="mock dark payroll.attendance-autofill"></td>
<td><img src="app-captures/dark/payroll.attendance-autofill.webp" width="480" alt="app dark payroll.attendance-autofill"></td>
</tr>
</table>

## light / masters.ledger-detail

SSIM 0.7754

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.ledger-detail.webp" width="480" alt="mock light masters.ledger-detail"></td>
<td><img src="app-captures/light/masters.ledger-detail.webp" width="480" alt="app light masters.ledger-detail"></td>
</tr>
</table>

## dark / journal.forex-class

SSIM 0.7755

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.forex-class.webp" width="480" alt="mock dark journal.forex-class"></td>
<td><img src="app-captures/dark/journal.forex-class.webp" width="480" alt="app dark journal.forex-class"></td>
</tr>
</table>

## hc / budgets.default

SSIM 0.7756

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budgets.default.webp" width="480" alt="mock hc budgets.default"></td>
<td><img src="app-captures/hc/budgets.default.webp" width="480" alt="app hc budgets.default"></td>
</tr>
</table>

## dark / journal.validation-error

SSIM 0.7758

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.validation-error.webp" width="480" alt="mock dark journal.validation-error"></td>
<td><img src="app-captures/dark/journal.validation-error.webp" width="480" alt="app dark journal.validation-error"></td>
</tr>
</table>

## light / masters.rcm-service-ledger

SSIM 0.7760

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.rcm-service-ledger.webp" width="480" alt="mock light masters.rcm-service-ledger"></td>
<td><img src="app-captures/light/masters.rcm-service-ledger.webp" width="480" alt="app light masters.rcm-service-ledger"></td>
</tr>
</table>

## light / balance-sheet.ledger-quarterly-configure

SSIM 0.7763

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.ledger-quarterly-configure.webp" width="480" alt="mock light balance-sheet.ledger-quarterly-configure"></td>
<td><img src="app-captures/light/balance-sheet.ledger-quarterly-configure.webp" width="480" alt="app light balance-sheet.ledger-quarterly-configure"></td>
</tr>
</table>

## light / stock-note.batch-new

SSIM 0.7763

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/stock-note.batch-new.webp" width="480" alt="mock light stock-note.batch-new"></td>
<td><img src="app-captures/light/stock-note.batch-new.webp" width="480" alt="app light stock-note.batch-new"></td>
</tr>
</table>

## dark / masters.party-price-level

SSIM 0.7764

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.party-price-level.webp" width="480" alt="mock dark masters.party-price-level"></td>
<td><img src="app-captures/dark/masters.party-price-level.webp" width="480" alt="app dark masters.party-price-level"></td>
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

## dark / contra.default

SSIM 0.7768

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/contra.default.webp" width="480" alt="mock dark contra.default"></td>
<td><img src="app-captures/dark/contra.default.webp" width="480" alt="app dark contra.default"></td>
</tr>
</table>

## light / tds.outstandings

SSIM 0.7770

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.outstandings.webp" width="480" alt="mock light tds.outstandings"></td>
<td><img src="app-captures/light/tds.outstandings.webp" width="480" alt="app light tds.outstandings"></td>
</tr>
</table>

## light / journal.forex-class

SSIM 0.7773

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.forex-class.webp" width="480" alt="mock light journal.forex-class"></td>
<td><img src="app-captures/light/journal.forex-class.webp" width="480" alt="app light journal.forex-class"></td>
</tr>
</table>

## hc / backup.updates-reduced-motion

SSIM 0.7774

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.updates-reduced-motion.webp" width="480" alt="mock hc backup.updates-reduced-motion"></td>
<td><img src="app-captures/hc/backup.updates-reduced-motion.webp" width="480" alt="app hc backup.updates-reduced-motion"></td>
</tr>
</table>

## hc / backup.updates-off

SSIM 0.7777

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/backup.updates-off.webp" width="480" alt="mock hc backup.updates-off"></td>
<td><img src="app-captures/hc/backup.updates-off.webp" width="480" alt="app hc backup.updates-off"></td>
</tr>
</table>

## hc / forex.default

SSIM 0.7777

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/forex.default.webp" width="480" alt="mock hc forex.default"></td>
<td><img src="app-captures/hc/forex.default.webp" width="480" alt="app hc forex.default"></td>
</tr>
</table>

## light / day-book.delete-refused

SSIM 0.7778

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/day-book.delete-refused.webp" width="480" alt="mock light day-book.delete-refused"></td>
<td><img src="app-captures/light/day-book.delete-refused.webp" width="480" alt="app light day-book.delete-refused"></td>
</tr>
</table>

## hc / forex.receivables

SSIM 0.7780

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/forex.receivables.webp" width="480" alt="mock hc forex.receivables"></td>
<td><img src="app-captures/hc/forex.receivables.webp" width="480" alt="app hc forex.receivables"></td>
</tr>
</table>

## light / tds.challans

SSIM 0.7781

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.challans.webp" width="480" alt="mock light tds.challans"></td>
<td><img src="app-captures/light/tds.challans.webp" width="480" alt="app light tds.challans"></td>
</tr>
</table>

## dark / payroll.features-refused

SSIM 0.7784

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.features-refused.webp" width="480" alt="mock dark payroll.features-refused"></td>
<td><img src="app-captures/dark/payroll.features-refused.webp" width="480" alt="app dark payroll.features-refused"></td>
</tr>
</table>

## light / forex.vouchers

SSIM 0.7784

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/forex.vouchers.webp" width="480" alt="mock light forex.vouchers"></td>
<td><img src="app-captures/light/forex.vouchers.webp" width="480" alt="app light forex.vouchers"></td>
</tr>
</table>

## dark / tds.outstandings

SSIM 0.7784

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.outstandings.webp" width="480" alt="mock dark tds.outstandings"></td>
<td><img src="app-captures/dark/tds.outstandings.webp" width="480" alt="app dark tds.outstandings"></td>
</tr>
</table>

## light / cost-centres.default

SSIM 0.7788

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cost-centres.default.webp" width="480" alt="mock light cost-centres.default"></td>
<td><img src="app-captures/light/cost-centres.default.webp" width="480" alt="app light cost-centres.default"></td>
</tr>
</table>

## light / balance-sheet.ledger-quarterly-total

SSIM 0.7790

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.ledger-quarterly-total.webp" width="480" alt="mock light balance-sheet.ledger-quarterly-total"></td>
<td><img src="app-captures/light/balance-sheet.ledger-quarterly-total.webp" width="480" alt="app light balance-sheet.ledger-quarterly-total"></td>
</tr>
</table>

## hc / cost-centres.ledger-breakup

SSIM 0.7790

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cost-centres.ledger-breakup.webp" width="480" alt="mock hc cost-centres.ledger-breakup"></td>
<td><img src="app-captures/hc/cost-centres.ledger-breakup.webp" width="480" alt="app hc cost-centres.ledger-breakup"></td>
</tr>
</table>

## light / masters.export-sales-ledger

SSIM 0.7795

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.export-sales-ledger.webp" width="480" alt="mock light masters.export-sales-ledger"></td>
<td><img src="app-captures/light/masters.export-sales-ledger.webp" width="480" alt="app light masters.export-sales-ledger"></td>
</tr>
</table>

## light / payroll.features-refused

SSIM 0.7797

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.features-refused.webp" width="480" alt="mock light payroll.features-refused"></td>
<td><img src="app-captures/light/payroll.features-refused.webp" width="480" alt="app light payroll.features-refused"></td>
</tr>
</table>

## hc / cash-flow.summary

SSIM 0.7800

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cash-flow.summary.webp" width="480" alt="mock hc cash-flow.summary"></td>
<td><img src="app-captures/hc/cash-flow.summary.webp" width="480" alt="app hc cash-flow.summary"></td>
</tr>
</table>

## light / cheque-book.removed

SSIM 0.7801

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cheque-book.removed.webp" width="480" alt="mock light cheque-book.removed"></td>
<td><img src="app-captures/light/cheque-book.removed.webp" width="480" alt="app light cheque-book.removed"></td>
</tr>
</table>

## dark / journal.save-ask

SSIM 0.7804

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.save-ask.webp" width="480" alt="mock dark journal.save-ask"></td>
<td><img src="app-captures/dark/journal.save-ask.webp" width="480" alt="app dark journal.save-ask"></td>
</tr>
</table>

## light / balance-sheet.ledger-quarterly

SSIM 0.7806

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/balance-sheet.ledger-quarterly.webp" width="480" alt="mock light balance-sheet.ledger-quarterly"></td>
<td><img src="app-captures/light/balance-sheet.ledger-quarterly.webp" width="480" alt="app light balance-sheet.ledger-quarterly"></td>
</tr>
</table>

## dark / cheque-book.removed

SSIM 0.7806

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cheque-book.removed.webp" width="480" alt="mock dark cheque-book.removed"></td>
<td><img src="app-captures/dark/cheque-book.removed.webp" width="480" alt="app dark cheque-book.removed"></td>
</tr>
</table>

## dark / hi.payment.account-list

SSIM 0.7807

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.payment.account-list.webp" width="480" alt="mock dark hi.payment.account-list"></td>
<td><img src="app-captures/dark/hi.payment.account-list.webp" width="480" alt="app dark hi.payment.account-list"></td>
</tr>
</table>

## light / setup.new-tab

SSIM 0.7807

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.new-tab.webp" width="480" alt="mock light setup.new-tab"></td>
<td><img src="app-captures/light/setup.new-tab.webp" width="480" alt="app light setup.new-tab"></td>
</tr>
</table>

## light / ai.ask.idle

SSIM 0.7809

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.ask.idle.webp" width="480" alt="mock light ai.ask.idle"></td>
<td><img src="app-captures/light/ai.ask.idle.webp" width="480" alt="app light ai.ask.idle"></td>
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

## light / forex.default

SSIM 0.7810

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/forex.default.webp" width="480" alt="mock light forex.default"></td>
<td><img src="app-captures/light/forex.default.webp" width="480" alt="app light forex.default"></td>
</tr>
</table>

## hc / budgets.empty

SSIM 0.7820

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budgets.empty.webp" width="480" alt="mock hc budgets.empty"></td>
<td><img src="app-captures/hc/budgets.empty.webp" width="480" alt="app hc budgets.empty"></td>
</tr>
</table>

## light / ai.quick-entry.read-failed

SSIM 0.7820

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.quick-entry.read-failed.webp" width="480" alt="mock light ai.quick-entry.read-failed"></td>
<td><img src="app-captures/light/ai.quick-entry.read-failed.webp" width="480" alt="app light ai.quick-entry.read-failed"></td>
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

## hc / masters.create-item

SSIM 0.7822

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.create-item.webp" width="480" alt="mock hc masters.create-item"></td>
<td><img src="app-captures/hc/masters.create-item.webp" width="480" alt="app hc masters.create-item"></td>
</tr>
</table>

## light / ai.quick-entry.loading

SSIM 0.7822

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.quick-entry.loading.webp" width="480" alt="mock light ai.quick-entry.loading"></td>
<td><img src="app-captures/light/ai.quick-entry.loading.webp" width="480" alt="app light ai.quick-entry.loading"></td>
</tr>
</table>

## hc / payroll.not-set

SSIM 0.7824

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.not-set.webp" width="480" alt="mock hc payroll.not-set"></td>
<td><img src="app-captures/hc/payroll.not-set.webp" width="480" alt="app hc payroll.not-set"></td>
</tr>
</table>

## light / physical-stock.alter

SSIM 0.7825

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/physical-stock.alter.webp" width="480" alt="mock light physical-stock.alter"></td>
<td><img src="app-captures/light/physical-stock.alter.webp" width="480" alt="app light physical-stock.alter"></td>
</tr>
</table>

## dark / stock-note.batch-new

SSIM 0.7826

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/stock-note.batch-new.webp" width="480" alt="mock dark stock-note.batch-new"></td>
<td><img src="app-captures/dark/stock-note.batch-new.webp" width="480" alt="app dark stock-note.batch-new"></td>
</tr>
</table>

## light / purchase.no-gst

SSIM 0.7826

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/purchase.no-gst.webp" width="480" alt="mock light purchase.no-gst"></td>
<td><img src="app-captures/light/purchase.no-gst.webp" width="480" alt="app light purchase.no-gst"></td>
</tr>
</table>

## hc / funds-flow.summary

SSIM 0.7830

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/funds-flow.summary.webp" width="480" alt="mock hc funds-flow.summary"></td>
<td><img src="app-captures/hc/funds-flow.summary.webp" width="480" alt="app hc funds-flow.summary"></td>
</tr>
</table>

## light / physical-stock.validation-error

SSIM 0.7830

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/physical-stock.validation-error.webp" width="480" alt="mock light physical-stock.validation-error"></td>
<td><img src="app-captures/light/physical-stock.validation-error.webp" width="480" alt="app light physical-stock.validation-error"></td>
</tr>
</table>

## dark / forex.vouchers

SSIM 0.7831

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/forex.vouchers.webp" width="480" alt="mock dark forex.vouchers"></td>
<td><img src="app-captures/dark/forex.vouchers.webp" width="480" alt="app dark forex.vouchers"></td>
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

## light / order-outstanding.preclose

SSIM 0.7835

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/order-outstanding.preclose.webp" width="480" alt="mock light order-outstanding.preclose"></td>
<td><img src="app-captures/light/order-outstanding.preclose.webp" width="480" alt="app light order-outstanding.preclose"></td>
</tr>
</table>

## hc / audit.unsupported

SSIM 0.7836

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/audit.unsupported.webp" width="480" alt="mock hc audit.unsupported"></td>
<td><img src="app-captures/hc/audit.unsupported.webp" width="480" alt="app hc audit.unsupported"></td>
</tr>
</table>

## hc / cheque-book.empty

SSIM 0.7844

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cheque-book.empty.webp" width="480" alt="mock hc cheque-book.empty"></td>
<td><img src="app-captures/hc/cheque-book.empty.webp" width="480" alt="app hc cheque-book.empty"></td>
</tr>
</table>

## light / gst-registrations.one

SSIM 0.7845

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst-registrations.one.webp" width="480" alt="mock light gst-registrations.one"></td>
<td><img src="app-captures/light/gst-registrations.one.webp" width="480" alt="app light gst-registrations.one"></td>
</tr>
</table>

## light / audit.integrity

SSIM 0.7846

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/audit.integrity.webp" width="480" alt="mock light audit.integrity"></td>
<td><img src="app-captures/light/audit.integrity.webp" width="480" alt="app light audit.integrity"></td>
</tr>
</table>

## hc / cost-centres.breakup

SSIM 0.7847

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cost-centres.breakup.webp" width="480" alt="mock hc cost-centres.breakup"></td>
<td><img src="app-captures/hc/cost-centres.breakup.webp" width="480" alt="app hc cost-centres.breakup"></td>
</tr>
</table>

## dark / forex.default

SSIM 0.7852

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/forex.default.webp" width="480" alt="mock dark forex.default"></td>
<td><img src="app-captures/dark/forex.default.webp" width="480" alt="app dark forex.default"></td>
</tr>
</table>

## light / journal.alter

SSIM 0.7852

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.alter.webp" width="480" alt="mock light journal.alter"></td>
<td><img src="app-captures/light/journal.alter.webp" width="480" alt="app light journal.alter"></td>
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

## dark / currencies.bills

SSIM 0.7853

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/currencies.bills.webp" width="480" alt="mock dark currencies.bills"></td>
<td><img src="app-captures/dark/currencies.bills.webp" width="480" alt="app dark currencies.bills"></td>
</tr>
</table>

## hc / payroll.features

SSIM 0.7854

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.features.webp" width="480" alt="mock hc payroll.features"></td>
<td><img src="app-captures/hc/payroll.features.webp" width="480" alt="app hc payroll.features"></td>
</tr>
</table>

## dark / currencies.adjust

SSIM 0.7857

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/currencies.adjust.webp" width="480" alt="mock dark currencies.adjust"></td>
<td><img src="app-captures/dark/currencies.adjust.webp" width="480" alt="app dark currencies.adjust"></td>
</tr>
</table>

## dark / einvoice.not-set

SSIM 0.7859

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/einvoice.not-set.webp" width="480" alt="mock dark einvoice.not-set"></td>
<td><img src="app-captures/dark/einvoice.not-set.webp" width="480" alt="app dark einvoice.not-set"></td>
</tr>
</table>

## dark / import.wizard-file-imported

SSIM 0.7860

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.wizard-file-imported.webp" width="480" alt="mock dark import.wizard-file-imported"></td>
<td><img src="app-captures/dark/import.wizard-file-imported.webp" width="480" alt="app dark import.wizard-file-imported"></td>
</tr>
</table>

## light / backup.updates-failed

SSIM 0.7860

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.updates-failed.webp" width="480" alt="mock light backup.updates-failed"></td>
<td><img src="app-captures/light/backup.updates-failed.webp" width="480" alt="app light backup.updates-failed"></td>
</tr>
</table>

## light / masters.voucher-type-alter

SSIM 0.7861

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.voucher-type-alter.webp" width="480" alt="mock light masters.voucher-type-alter"></td>
<td><img src="app-captures/light/masters.voucher-type-alter.webp" width="480" alt="app light masters.voucher-type-alter"></td>
</tr>
</table>

## hc / masters.items-empty

SSIM 0.7864

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.items-empty.webp" width="480" alt="mock hc masters.items-empty"></td>
<td><img src="app-captures/hc/masters.items-empty.webp" width="480" alt="app hc masters.items-empty"></td>
</tr>
</table>

## hc / masters.empty

SSIM 0.7865

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.empty.webp" width="480" alt="mock hc masters.empty"></td>
<td><img src="app-captures/hc/masters.empty.webp" width="480" alt="app hc masters.empty"></td>
</tr>
</table>

## light / einvoice.not-set

SSIM 0.7865

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/einvoice.not-set.webp" width="480" alt="mock light einvoice.not-set"></td>
<td><img src="app-captures/light/einvoice.not-set.webp" width="480" alt="app light einvoice.not-set"></td>
</tr>
</table>

## dark / setup.new-tab

SSIM 0.7867

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.new-tab.webp" width="480" alt="mock dark setup.new-tab"></td>
<td><img src="app-captures/dark/setup.new-tab.webp" width="480" alt="app dark setup.new-tab"></td>
</tr>
</table>

## light / currencies.bills

SSIM 0.7868

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/currencies.bills.webp" width="480" alt="mock light currencies.bills"></td>
<td><img src="app-captures/light/currencies.bills.webp" width="480" alt="app light currencies.bills"></td>
</tr>
</table>

## hc / bank.empty

SSIM 0.7869

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank.empty.webp" width="480" alt="mock hc bank.empty"></td>
<td><img src="app-captures/hc/bank.empty.webp" width="480" alt="app hc bank.empty"></td>
</tr>
</table>

## light / physical-stock.counted

SSIM 0.7869

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/physical-stock.counted.webp" width="480" alt="mock light physical-stock.counted"></td>
<td><img src="app-captures/light/physical-stock.counted.webp" width="480" alt="app light physical-stock.counted"></td>
</tr>
</table>

## dark / payroll.master-in-use

SSIM 0.7869

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.master-in-use.webp" width="480" alt="mock dark payroll.master-in-use"></td>
<td><img src="app-captures/dark/payroll.master-in-use.webp" width="480" alt="app dark payroll.master-in-use"></td>
</tr>
</table>

## dark / order-outstanding.preclose

SSIM 0.7871

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/order-outstanding.preclose.webp" width="480" alt="mock dark order-outstanding.preclose"></td>
<td><img src="app-captures/dark/order-outstanding.preclose.webp" width="480" alt="app dark order-outstanding.preclose"></td>
</tr>
</table>

## light / masters.party-price-level

SSIM 0.7876

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.party-price-level.webp" width="480" alt="mock light masters.party-price-level"></td>
<td><img src="app-captures/light/masters.party-price-level.webp" width="480" alt="app light masters.party-price-level"></td>
</tr>
</table>

## light / physical-stock.manual-override

SSIM 0.7877

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/physical-stock.manual-override.webp" width="480" alt="mock light physical-stock.manual-override"></td>
<td><img src="app-captures/light/physical-stock.manual-override.webp" width="480" alt="app light physical-stock.manual-override"></td>
</tr>
</table>

## dark / masters.voucher-type-alter

SSIM 0.7877

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.voucher-type-alter.webp" width="480" alt="mock dark masters.voucher-type-alter"></td>
<td><img src="app-captures/dark/masters.voucher-type-alter.webp" width="480" alt="app dark masters.voucher-type-alter"></td>
</tr>
</table>

## light / currencies.adjust

SSIM 0.7879

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/currencies.adjust.webp" width="480" alt="mock light currencies.adjust"></td>
<td><img src="app-captures/light/currencies.adjust.webp" width="480" alt="app light currencies.adjust"></td>
</tr>
</table>

## dark / purchase.no-gst

SSIM 0.7880

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/purchase.no-gst.webp" width="480" alt="mock dark purchase.no-gst"></td>
<td><img src="app-captures/dark/purchase.no-gst.webp" width="480" alt="app dark purchase.no-gst"></td>
</tr>
</table>

## light / journal.multi-user

SSIM 0.7880

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.multi-user.webp" width="480" alt="mock light journal.multi-user"></td>
<td><img src="app-captures/light/journal.multi-user.webp" width="480" alt="app light journal.multi-user"></td>
</tr>
</table>

## light / payroll.type-create

SSIM 0.7881

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.type-create.webp" width="480" alt="mock light payroll.type-create"></td>
<td><img src="app-captures/light/payroll.type-create.webp" width="480" alt="app light payroll.type-create"></td>
</tr>
</table>

## light / forex.ledger

SSIM 0.7891

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/forex.ledger.webp" width="480" alt="mock light forex.ledger"></td>
<td><img src="app-captures/light/forex.ledger.webp" width="480" alt="app light forex.ledger"></td>
</tr>
</table>

## dark / physical-stock.alter

SSIM 0.7891

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/physical-stock.alter.webp" width="480" alt="mock dark physical-stock.alter"></td>
<td><img src="app-captures/dark/physical-stock.alter.webp" width="480" alt="app dark physical-stock.alter"></td>
</tr>
</table>

## hc / setup.company-composition

SSIM 0.7894

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.company-composition.webp" width="480" alt="mock hc setup.company-composition"></td>
<td><img src="app-captures/hc/setup.company-composition.webp" width="480" alt="app hc setup.company-composition"></td>
</tr>
</table>

## light / payroll.master-in-use

SSIM 0.7894

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.master-in-use.webp" width="480" alt="mock light payroll.master-in-use"></td>
<td><img src="app-captures/light/payroll.master-in-use.webp" width="480" alt="app light payroll.master-in-use"></td>
</tr>
</table>

## hc / cheque-book.default

SSIM 0.7894

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cheque-book.default.webp" width="480" alt="mock hc cheque-book.default"></td>
<td><img src="app-captures/hc/cheque-book.default.webp" width="480" alt="app hc cheque-book.default"></td>
</tr>
</table>

## light / journal.default

SSIM 0.7895

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.default.webp" width="480" alt="mock light journal.default"></td>
<td><img src="app-captures/light/journal.default.webp" width="480" alt="app light journal.default"></td>
</tr>
</table>

## hc / lan.stop-ask

SSIM 0.7895

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/lan.stop-ask.webp" width="480" alt="mock hc lan.stop-ask"></td>
<td><img src="app-captures/hc/lan.stop-ask.webp" width="480" alt="app hc lan.stop-ask"></td>
</tr>
</table>

## light / setup.company-state-list

SSIM 0.7896

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.company-state-list.webp" width="480" alt="mock light setup.company-state-list"></td>
<td><img src="app-captures/light/setup.company-state-list.webp" width="480" alt="app light setup.company-state-list"></td>
</tr>
</table>

## hc / gst.recon-locked

SSIM 0.7896

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.recon-locked.webp" width="480" alt="mock hc gst.recon-locked"></td>
<td><img src="app-captures/hc/gst.recon-locked.webp" width="480" alt="app hc gst.recon-locked"></td>
</tr>
</table>

## dark / setup.company-state-list

SSIM 0.7897

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.company-state-list.webp" width="480" alt="mock dark setup.company-state-list"></td>
<td><img src="app-captures/dark/setup.company-state-list.webp" width="480" alt="app dark setup.company-state-list"></td>
</tr>
</table>

## light / masters.voucher-type-create

SSIM 0.7898

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.voucher-type-create.webp" width="480" alt="mock light masters.voucher-type-create"></td>
<td><img src="app-captures/light/masters.voucher-type-create.webp" width="480" alt="app light masters.voucher-type-create"></td>
</tr>
</table>

## dark / day-book.cancel-question

SSIM 0.7901

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/day-book.cancel-question.webp" width="480" alt="mock dark day-book.cancel-question"></td>
<td><img src="app-captures/dark/day-book.cancel-question.webp" width="480" alt="app dark day-book.cancel-question"></td>
</tr>
</table>

## light / payroll.unit-create

SSIM 0.7902

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.unit-create.webp" width="480" alt="mock light payroll.unit-create"></td>
<td><img src="app-captures/light/payroll.unit-create.webp" width="480" alt="app light payroll.unit-create"></td>
</tr>
</table>

## dark / physical-stock.validation-error

SSIM 0.7904

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/physical-stock.validation-error.webp" width="480" alt="mock dark physical-stock.validation-error"></td>
<td><img src="app-captures/dark/physical-stock.validation-error.webp" width="480" alt="app dark physical-stock.validation-error"></td>
</tr>
</table>

## hc / day-book.altered-invoice

SSIM 0.7904

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/day-book.altered-invoice.webp" width="480" alt="mock hc day-book.altered-invoice"></td>
<td><img src="app-captures/hc/day-book.altered-invoice.webp" width="480" alt="app hc day-book.altered-invoice"></td>
</tr>
</table>

## dark / home.loading

SSIM 0.7905

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.loading.webp" width="480" alt="mock dark home.loading"></td>
<td><img src="app-captures/dark/home.loading.webp" width="480" alt="app dark home.loading"></td>
</tr>
</table>

## dark / gst-registrations.one

SSIM 0.7906

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst-registrations.one.webp" width="480" alt="mock dark gst-registrations.one"></td>
<td><img src="app-captures/dark/gst-registrations.one.webp" width="480" alt="app dark gst-registrations.one"></td>
</tr>
</table>

## dark / physical-stock.manual-override

SSIM 0.7907

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/physical-stock.manual-override.webp" width="480" alt="mock dark physical-stock.manual-override"></td>
<td><img src="app-captures/dark/physical-stock.manual-override.webp" width="480" alt="app dark physical-stock.manual-override"></td>
</tr>
</table>

## hc / cheque-register.default

SSIM 0.7909

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cheque-register.default.webp" width="480" alt="mock hc cheque-register.default"></td>
<td><img src="app-captures/hc/cheque-register.default.webp" width="480" alt="app hc cheque-register.default"></td>
</tr>
</table>

## dark / masters.voucher-type-create

SSIM 0.7914

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.voucher-type-create.webp" width="480" alt="mock dark masters.voucher-type-create"></td>
<td><img src="app-captures/dark/masters.voucher-type-create.webp" width="480" alt="app dark masters.voucher-type-create"></td>
</tr>
</table>

## light / payroll.salary-list

SSIM 0.7914

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.salary-list.webp" width="480" alt="mock light payroll.salary-list"></td>
<td><img src="app-captures/light/payroll.salary-list.webp" width="480" alt="app light payroll.salary-list"></td>
</tr>
</table>

## dark / forex.ledger

SSIM 0.7915

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/forex.ledger.webp" width="480" alt="mock dark forex.ledger"></td>
<td><img src="app-captures/dark/forex.ledger.webp" width="480" alt="app dark forex.ledger"></td>
</tr>
</table>

## dark / payroll.salary-list

SSIM 0.7915

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.salary-list.webp" width="480" alt="mock dark payroll.salary-list"></td>
<td><img src="app-captures/dark/payroll.salary-list.webp" width="480" alt="app dark payroll.salary-list"></td>
</tr>
</table>

## dark / journal.multi-user

SSIM 0.7915

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.multi-user.webp" width="480" alt="mock dark journal.multi-user"></td>
<td><img src="app-captures/dark/journal.multi-user.webp" width="480" alt="app dark journal.multi-user"></td>
</tr>
</table>

## dark / cost-centres.default

SSIM 0.7916

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cost-centres.default.webp" width="480" alt="mock dark cost-centres.default"></td>
<td><img src="app-captures/dark/cost-centres.default.webp" width="480" alt="app dark cost-centres.default"></td>
</tr>
</table>

## dark / tds.not-enabled

SSIM 0.7916

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/tds.not-enabled.webp" width="480" alt="mock dark tds.not-enabled"></td>
<td><img src="app-captures/dark/tds.not-enabled.webp" width="480" alt="app dark tds.not-enabled"></td>
</tr>
</table>

## dark / payroll.type-create

SSIM 0.7919

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.type-create.webp" width="480" alt="mock dark payroll.type-create"></td>
<td><img src="app-captures/dark/payroll.type-create.webp" width="480" alt="app dark payroll.type-create"></td>
</tr>
</table>

## hc / masters.voucher-type-manual

SSIM 0.7922

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/masters.voucher-type-manual.webp" width="480" alt="mock hc masters.voucher-type-manual"></td>
<td><img src="app-captures/hc/masters.voucher-type-manual.webp" width="480" alt="app hc masters.voucher-type-manual"></td>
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

## light / cost-centres.ledger-breakup

SSIM 0.7928

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cost-centres.ledger-breakup.webp" width="480" alt="mock light cost-centres.ledger-breakup"></td>
<td><img src="app-captures/light/cost-centres.ledger-breakup.webp" width="480" alt="app light cost-centres.ledger-breakup"></td>
</tr>
</table>

## dark / physical-stock.counted

SSIM 0.7929

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/physical-stock.counted.webp" width="480" alt="mock dark physical-stock.counted"></td>
<td><img src="app-captures/dark/physical-stock.counted.webp" width="480" alt="app dark physical-stock.counted"></td>
</tr>
</table>

## light / cost-centres.breakup

SSIM 0.7930

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cost-centres.breakup.webp" width="480" alt="mock light cost-centres.breakup"></td>
<td><img src="app-captures/light/cost-centres.breakup.webp" width="480" alt="app light cost-centres.breakup"></td>
</tr>
</table>

## dark / journal.default

SSIM 0.7930

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.default.webp" width="480" alt="mock dark journal.default"></td>
<td><img src="app-captures/dark/journal.default.webp" width="480" alt="app dark journal.default"></td>
</tr>
</table>

## dark / journal.alter

SSIM 0.7932

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.alter.webp" width="480" alt="mock dark journal.alter"></td>
<td><img src="app-captures/dark/journal.alter.webp" width="480" alt="app dark journal.alter"></td>
</tr>
</table>

## dark / payroll.unit-create

SSIM 0.7938

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.unit-create.webp" width="480" alt="mock dark payroll.unit-create"></td>
<td><img src="app-captures/dark/payroll.unit-create.webp" width="480" alt="app dark payroll.unit-create"></td>
</tr>
</table>

## hc / day-book.empty

SSIM 0.7939

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/day-book.empty.webp" width="480" alt="mock hc day-book.empty"></td>
<td><img src="app-captures/hc/day-book.empty.webp" width="480" alt="app hc day-book.empty"></td>
</tr>
</table>

## dark / import.wizard-map

SSIM 0.7939

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.wizard-map.webp" width="480" alt="mock dark import.wizard-map"></td>
<td><img src="app-captures/dark/import.wizard-map.webp" width="480" alt="app dark import.wizard-map"></td>
</tr>
</table>

## hc / security.off

SSIM 0.7940

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.off.webp" width="480" alt="mock hc security.off"></td>
<td><img src="app-captures/hc/security.off.webp" width="480" alt="app hc security.off"></td>
</tr>
</table>

## light / setup.company-composition

SSIM 0.7942

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.company-composition.webp" width="480" alt="mock light setup.company-composition"></td>
<td><img src="app-captures/light/setup.company-composition.webp" width="480" alt="app light setup.company-composition"></td>
</tr>
</table>

## dark / start.opening

SSIM 0.7946

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/start.opening.webp" width="480" alt="mock dark start.opening"></td>
<td><img src="app-captures/dark/start.opening.webp" width="480" alt="app dark start.opening"></td>
</tr>
</table>

## light / ai.quick-entry.idle

SSIM 0.7946

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.quick-entry.idle.webp" width="480" alt="mock light ai.quick-entry.idle"></td>
<td><img src="app-captures/light/ai.quick-entry.idle.webp" width="480" alt="app light ai.quick-entry.idle"></td>
</tr>
</table>

## light / contra.validation-error

SSIM 0.7946

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/contra.validation-error.webp" width="480" alt="mock light contra.validation-error"></td>
<td><img src="app-captures/light/contra.validation-error.webp" width="480" alt="app light contra.validation-error"></td>
</tr>
</table>

## dark / home.empty

SSIM 0.7951

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.empty.webp" width="480" alt="mock dark home.empty"></td>
<td><img src="app-captures/dark/home.empty.webp" width="480" alt="app dark home.empty"></td>
</tr>
</table>

## light / sales-invoice.loading

SSIM 0.7951

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/sales-invoice.loading.webp" width="480" alt="mock light sales-invoice.loading"></td>
<td><img src="app-captures/light/sales-invoice.loading.webp" width="480" alt="app light sales-invoice.loading"></td>
</tr>
</table>

## hc / batch-summary.default

SSIM 0.7952

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/batch-summary.default.webp" width="480" alt="mock hc batch-summary.default"></td>
<td><img src="app-captures/hc/batch-summary.default.webp" width="480" alt="app hc batch-summary.default"></td>
</tr>
</table>

## hc / security.user-alter

SSIM 0.7954

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.user-alter.webp" width="480" alt="mock hc security.user-alter"></td>
<td><img src="app-captures/hc/security.user-alter.webp" width="480" alt="app hc security.user-alter"></td>
</tr>
</table>

## light / cheque-book.range-form

SSIM 0.7957

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cheque-book.range-form.webp" width="480" alt="mock light cheque-book.range-form"></td>
<td><img src="app-captures/light/cheque-book.range-form.webp" width="480" alt="app light cheque-book.range-form"></td>
</tr>
</table>

## dark / import.wizard-detected

SSIM 0.7960

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.wizard-detected.webp" width="480" alt="mock dark import.wizard-detected"></td>
<td><img src="app-captures/dark/import.wizard-detected.webp" width="480" alt="app dark import.wizard-detected"></td>
</tr>
</table>

## dark / setup.company-composition

SSIM 0.7961

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.company-composition.webp" width="480" alt="mock dark setup.company-composition"></td>
<td><img src="app-captures/dark/setup.company-composition.webp" width="480" alt="app dark setup.company-composition"></td>
</tr>
</table>

## hc / setup.gstin-error

SSIM 0.7963

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.gstin-error.webp" width="480" alt="mock hc setup.gstin-error"></td>
<td><img src="app-captures/hc/setup.gstin-error.webp" width="480" alt="app hc setup.gstin-error"></td>
</tr>
</table>

## light / backup.updates-none

SSIM 0.7964

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.updates-none.webp" width="480" alt="mock light backup.updates-none"></td>
<td><img src="app-captures/light/backup.updates-none.webp" width="480" alt="app light backup.updates-none"></td>
</tr>
</table>

## light / budgets.default

SSIM 0.7964

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budgets.default.webp" width="480" alt="mock light budgets.default"></td>
<td><img src="app-captures/light/budgets.default.webp" width="480" alt="app light budgets.default"></td>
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

## light / budget-variance.default

SSIM 0.7965

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budget-variance.default.webp" width="480" alt="mock light budget-variance.default"></td>
<td><img src="app-captures/light/budget-variance.default.webp" width="480" alt="app light budget-variance.default"></td>
</tr>
</table>

## light / home.loading

SSIM 0.7966

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.loading.webp" width="480" alt="mock light home.loading"></td>
<td><img src="app-captures/light/home.loading.webp" width="480" alt="app light home.loading"></td>
</tr>
</table>

## hc / start.switch

SSIM 0.7967

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/start.switch.webp" width="480" alt="mock hc start.switch"></td>
<td><img src="app-captures/hc/start.switch.webp" width="480" alt="app hc start.switch"></td>
</tr>
</table>

## light / batch-summary.default

SSIM 0.7971

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/batch-summary.default.webp" width="480" alt="mock light batch-summary.default"></td>
<td><img src="app-captures/light/batch-summary.default.webp" width="480" alt="app light batch-summary.default"></td>
</tr>
</table>

## light / tds.not-enabled

SSIM 0.7977

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/tds.not-enabled.webp" width="480" alt="mock light tds.not-enabled"></td>
<td><img src="app-captures/light/tds.not-enabled.webp" width="480" alt="app light tds.not-enabled"></td>
</tr>
</table>

## hc / security.user-new

SSIM 0.7977

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.user-new.webp" width="480" alt="mock hc security.user-new"></td>
<td><img src="app-captures/hc/security.user-new.webp" width="480" alt="app hc security.user-new"></td>
</tr>
</table>

## dark / cheque-book.range-form

SSIM 0.7979

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cheque-book.range-form.webp" width="480" alt="mock dark cheque-book.range-form"></td>
<td><img src="app-captures/dark/cheque-book.range-form.webp" width="480" alt="app dark cheque-book.range-form"></td>
</tr>
</table>

## hc / import.wizard-pull-cancelled

SSIM 0.7983

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.wizard-pull-cancelled.webp" width="480" alt="mock hc import.wizard-pull-cancelled"></td>
<td><img src="app-captures/hc/import.wizard-pull-cancelled.webp" width="480" alt="app hc import.wizard-pull-cancelled"></td>
</tr>
</table>

## light / payroll.masters

SSIM 0.7983

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.masters.webp" width="480" alt="mock light payroll.masters"></td>
<td><img src="app-captures/light/payroll.masters.webp" width="480" alt="app light payroll.masters"></td>
</tr>
</table>

## light / budgets.line-form

SSIM 0.7985

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budgets.line-form.webp" width="480" alt="mock light budgets.line-form"></td>
<td><img src="app-captures/light/budgets.line-form.webp" width="480" alt="app light budgets.line-form"></td>
</tr>
</table>

## dark / budget-variance.default

SSIM 0.7988

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budget-variance.default.webp" width="480" alt="mock dark budget-variance.default"></td>
<td><img src="app-captures/dark/budget-variance.default.webp" width="480" alt="app dark budget-variance.default"></td>
</tr>
</table>

## dark / payroll.masters

SSIM 0.7988

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.masters.webp" width="480" alt="mock dark payroll.masters"></td>
<td><img src="app-captures/dark/payroll.masters.webp" width="480" alt="app dark payroll.masters"></td>
</tr>
</table>

## light / import.wizard-detected

SSIM 0.7993

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.wizard-detected.webp" width="480" alt="mock light import.wizard-detected"></td>
<td><img src="app-captures/light/import.wizard-detected.webp" width="480" alt="app light import.wizard-detected"></td>
</tr>
</table>

## light / home.empty

SSIM 0.7994

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.empty.webp" width="480" alt="mock light home.empty"></td>
<td><img src="app-captures/light/home.empty.webp" width="480" alt="app light home.empty"></td>
</tr>
</table>

## light / masters.gstin-error

SSIM 0.7998

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.gstin-error.webp" width="480" alt="mock light masters.gstin-error"></td>
<td><img src="app-captures/light/masters.gstin-error.webp" width="480" alt="app light masters.gstin-error"></td>
</tr>
</table>

## dark / masters.gstin-error

SSIM 0.8004

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.gstin-error.webp" width="480" alt="mock dark masters.gstin-error"></td>
<td><img src="app-captures/dark/masters.gstin-error.webp" width="480" alt="app dark masters.gstin-error"></td>
</tr>
</table>

## light / import.wizard-map

SSIM 0.8008

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.wizard-map.webp" width="480" alt="mock light import.wizard-map"></td>
<td><img src="app-captures/light/import.wizard-map.webp" width="480" alt="app light import.wizard-map"></td>
</tr>
</table>

## dark / contra.validation-error

SSIM 0.8009

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/contra.validation-error.webp" width="480" alt="mock dark contra.validation-error"></td>
<td><img src="app-captures/dark/contra.validation-error.webp" width="480" alt="app dark contra.validation-error"></td>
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

## dark / budgets.line-form

SSIM 0.8014

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budgets.line-form.webp" width="480" alt="mock dark budgets.line-form"></td>
<td><img src="app-captures/dark/budgets.line-form.webp" width="480" alt="app dark budgets.line-form"></td>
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

## hc / payroll.statutory-off

SSIM 0.8018

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.statutory-off.webp" width="480" alt="mock hc payroll.statutory-off"></td>
<td><img src="app-captures/hc/payroll.statutory-off.webp" width="480" alt="app hc payroll.statutory-off"></td>
</tr>
</table>

## dark / masters.create-ledger

SSIM 0.8021

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.create-ledger.webp" width="480" alt="mock dark masters.create-ledger"></td>
<td><img src="app-captures/dark/masters.create-ledger.webp" width="480" alt="app dark masters.create-ledger"></td>
</tr>
</table>

## light / masters.create-ledger

SSIM 0.8022

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.create-ledger.webp" width="480" alt="mock light masters.create-ledger"></td>
<td><img src="app-captures/light/masters.create-ledger.webp" width="480" alt="app light masters.create-ledger"></td>
</tr>
</table>

## dark / day-book.delete-refused

SSIM 0.8023

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/day-book.delete-refused.webp" width="480" alt="mock dark day-book.delete-refused"></td>
<td><img src="app-captures/dark/day-book.delete-refused.webp" width="480" alt="app dark day-book.delete-refused"></td>
</tr>
</table>

## light / payroll.group-create

SSIM 0.8025

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.group-create.webp" width="480" alt="mock light payroll.group-create"></td>
<td><img src="app-captures/light/payroll.group-create.webp" width="480" alt="app light payroll.group-create"></td>
</tr>
</table>

## dark / cost-centres.breakup

SSIM 0.8026

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cost-centres.breakup.webp" width="480" alt="mock dark cost-centres.breakup"></td>
<td><img src="app-captures/dark/cost-centres.breakup.webp" width="480" alt="app dark cost-centres.breakup"></td>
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

## dark / sales-invoice.loading

SSIM 0.8029

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/sales-invoice.loading.webp" width="480" alt="mock dark sales-invoice.loading"></td>
<td><img src="app-captures/dark/sales-invoice.loading.webp" width="480" alt="app dark sales-invoice.loading"></td>
</tr>
</table>

## hc / setup.company

SSIM 0.8031

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.company.webp" width="480" alt="mock hc setup.company"></td>
<td><img src="app-captures/hc/setup.company.webp" width="480" alt="app hc setup.company"></td>
</tr>
</table>

## dark / cost-centres.ledger-breakup

SSIM 0.8033

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cost-centres.ledger-breakup.webp" width="480" alt="mock dark cost-centres.ledger-breakup"></td>
<td><img src="app-captures/dark/cost-centres.ledger-breakup.webp" width="480" alt="app dark cost-centres.ledger-breakup"></td>
</tr>
</table>

## dark / budgets.default

SSIM 0.8034

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budgets.default.webp" width="480" alt="mock dark budgets.default"></td>
<td><img src="app-captures/dark/budgets.default.webp" width="480" alt="app dark budgets.default"></td>
</tr>
</table>

## hc / gst.recon-empty

SSIM 0.8035

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.recon-empty.webp" width="480" alt="mock hc gst.recon-empty"></td>
<td><img src="app-captures/hc/gst.recon-empty.webp" width="480" alt="app hc gst.recon-empty"></td>
</tr>
</table>

## light / payroll.employee-under-create

SSIM 0.8035

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.employee-under-create.webp" width="480" alt="mock light payroll.employee-under-create"></td>
<td><img src="app-captures/light/payroll.employee-under-create.webp" width="480" alt="app light payroll.employee-under-create"></td>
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

## hc / budgets.budget-form

SSIM 0.8036

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budgets.budget-form.webp" width="480" alt="mock hc budgets.budget-form"></td>
<td><img src="app-captures/hc/budgets.budget-form.webp" width="480" alt="app hc budgets.budget-form"></td>
</tr>
</table>

## light / cheque-book.default

SSIM 0.8037

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cheque-book.default.webp" width="480" alt="mock light cheque-book.default"></td>
<td><img src="app-captures/light/cheque-book.default.webp" width="480" alt="app light cheque-book.default"></td>
</tr>
</table>

## light / masters.create-item-batches

SSIM 0.8037

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.create-item-batches.webp" width="480" alt="mock light masters.create-item-batches"></td>
<td><img src="app-captures/light/masters.create-item-batches.webp" width="480" alt="app light masters.create-item-batches"></td>
</tr>
</table>

## dark / payroll.group-create

SSIM 0.8039

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.group-create.webp" width="480" alt="mock dark payroll.group-create"></td>
<td><img src="app-captures/dark/payroll.group-create.webp" width="480" alt="app dark payroll.group-create"></td>
</tr>
</table>

## light / import.wizard-file-imported

SSIM 0.8041

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.wizard-file-imported.webp" width="480" alt="mock light import.wizard-file-imported"></td>
<td><img src="app-captures/light/import.wizard-file-imported.webp" width="480" alt="app light import.wizard-file-imported"></td>
</tr>
</table>

## light / ask.gate-reading

SSIM 0.8051

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ask.gate-reading.webp" width="480" alt="mock light ask.gate-reading"></td>
<td><img src="app-captures/light/ask.gate-reading.webp" width="480" alt="app light ask.gate-reading"></td>
</tr>
</table>

## light / physical-stock.multi-user

SSIM 0.8055

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/physical-stock.multi-user.webp" width="480" alt="mock light physical-stock.multi-user"></td>
<td><img src="app-captures/light/physical-stock.multi-user.webp" width="480" alt="app light physical-stock.multi-user"></td>
</tr>
</table>

## dark / payroll.employee-under-create

SSIM 0.8059

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.employee-under-create.webp" width="480" alt="mock dark payroll.employee-under-create"></td>
<td><img src="app-captures/dark/payroll.employee-under-create.webp" width="480" alt="app dark payroll.employee-under-create"></td>
</tr>
</table>

## light / forex.receivables

SSIM 0.8062

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/forex.receivables.webp" width="480" alt="mock light forex.receivables"></td>
<td><img src="app-captures/light/forex.receivables.webp" width="480" alt="app light forex.receivables"></td>
</tr>
</table>

## dark / import.wizard-last-year

SSIM 0.8068

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.wizard-last-year.webp" width="480" alt="mock dark import.wizard-last-year"></td>
<td><img src="app-captures/dark/import.wizard-last-year.webp" width="480" alt="app dark import.wizard-last-year"></td>
</tr>
</table>

## light / physical-stock.default

SSIM 0.8070

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/physical-stock.default.webp" width="480" alt="mock light physical-stock.default"></td>
<td><img src="app-captures/light/physical-stock.default.webp" width="480" alt="app light physical-stock.default"></td>
</tr>
</table>

## hc / ai.purchase-bill.choose

SSIM 0.8072

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.purchase-bill.choose.webp" width="480" alt="mock hc ai.purchase-bill.choose"></td>
<td><img src="app-captures/hc/ai.purchase-bill.choose.webp" width="480" alt="app hc ai.purchase-bill.choose"></td>
</tr>
</table>

## light / security.recovery-key

SSIM 0.8073

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.recovery-key.webp" width="480" alt="mock light security.recovery-key"></td>
<td><img src="app-captures/light/security.recovery-key.webp" width="480" alt="app light security.recovery-key"></td>
</tr>
</table>

## dark / import.wizard-file-chosen

SSIM 0.8078

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.wizard-file-chosen.webp" width="480" alt="mock dark import.wizard-file-chosen"></td>
<td><img src="app-captures/dark/import.wizard-file-chosen.webp" width="480" alt="app dark import.wizard-file-chosen"></td>
</tr>
</table>

## light / godown-summary.default

SSIM 0.8081

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/godown-summary.default.webp" width="480" alt="mock light godown-summary.default"></td>
<td><img src="app-captures/light/godown-summary.default.webp" width="480" alt="app light godown-summary.default"></td>
</tr>
</table>

## dark / forex.receivables

SSIM 0.8084

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/forex.receivables.webp" width="480" alt="mock dark forex.receivables"></td>
<td><img src="app-captures/dark/forex.receivables.webp" width="480" alt="app dark forex.receivables"></td>
</tr>
</table>

## dark / masters.create-item-batches

SSIM 0.8085

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.create-item-batches.webp" width="480" alt="mock dark masters.create-item-batches"></td>
<td><img src="app-captures/dark/masters.create-item-batches.webp" width="480" alt="app dark masters.create-item-batches"></td>
</tr>
</table>

## dark / physical-stock.multi-user

SSIM 0.8086

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/physical-stock.multi-user.webp" width="480" alt="mock dark physical-stock.multi-user"></td>
<td><img src="app-captures/dark/physical-stock.multi-user.webp" width="480" alt="app dark physical-stock.multi-user"></td>
</tr>
</table>

## light / cheque-book.empty

SSIM 0.8086

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cheque-book.empty.webp" width="480" alt="mock light cheque-book.empty"></td>
<td><img src="app-captures/light/cheque-book.empty.webp" width="480" alt="app light cheque-book.empty"></td>
</tr>
</table>

## hc / ai.purchase-bill.error

SSIM 0.8088

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai.purchase-bill.error.webp" width="480" alt="mock hc ai.purchase-bill.error"></td>
<td><img src="app-captures/hc/ai.purchase-bill.error.webp" width="480" alt="app hc ai.purchase-bill.error"></td>
</tr>
</table>

## dark / budgets.removed

SSIM 0.8088

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budgets.removed.webp" width="480" alt="mock dark budgets.removed"></td>
<td><img src="app-captures/dark/budgets.removed.webp" width="480" alt="app dark budgets.removed"></td>
</tr>
</table>

## dark / godown-summary.default

SSIM 0.8090

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/godown-summary.default.webp" width="480" alt="mock dark godown-summary.default"></td>
<td><img src="app-captures/dark/godown-summary.default.webp" width="480" alt="app dark godown-summary.default"></td>
</tr>
</table>

## light / bank.import-error

SSIM 0.8092

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank.import-error.webp" width="480" alt="mock light bank.import-error"></td>
<td><img src="app-captures/light/bank.import-error.webp" width="480" alt="app light bank.import-error"></td>
</tr>
</table>

## light / setup.company

SSIM 0.8097

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.company.webp" width="480" alt="mock light setup.company"></td>
<td><img src="app-captures/light/setup.company.webp" width="480" alt="app light setup.company"></td>
</tr>
</table>

## light / journal.discard-ask

SSIM 0.8098

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.discard-ask.webp" width="480" alt="mock light journal.discard-ask"></td>
<td><img src="app-captures/light/journal.discard-ask.webp" width="480" alt="app light journal.discard-ask"></td>
</tr>
</table>

## dark / payroll.not-set

SSIM 0.8100

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.not-set.webp" width="480" alt="mock dark payroll.not-set"></td>
<td><img src="app-captures/dark/payroll.not-set.webp" width="480" alt="app dark payroll.not-set"></td>
</tr>
</table>

## dark / physical-stock.default

SSIM 0.8100

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/physical-stock.default.webp" width="480" alt="mock dark physical-stock.default"></td>
<td><img src="app-captures/dark/physical-stock.default.webp" width="480" alt="app dark physical-stock.default"></td>
</tr>
</table>

## dark / security.recovery-key

SSIM 0.8101

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.recovery-key.webp" width="480" alt="mock dark security.recovery-key"></td>
<td><img src="app-captures/dark/security.recovery-key.webp" width="480" alt="app dark security.recovery-key"></td>
</tr>
</table>

## dark / setup.company

SSIM 0.8106

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.company.webp" width="480" alt="mock dark setup.company"></td>
<td><img src="app-captures/dark/setup.company.webp" width="480" alt="app dark setup.company"></td>
</tr>
</table>

## light / budgets.removed

SSIM 0.8108

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budgets.removed.webp" width="480" alt="mock light budgets.removed"></td>
<td><img src="app-captures/light/budgets.removed.webp" width="480" alt="app light budgets.removed"></td>
</tr>
</table>

## dark / cheque-book.default

SSIM 0.8111

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cheque-book.default.webp" width="480" alt="mock dark cheque-book.default"></td>
<td><img src="app-captures/dark/cheque-book.default.webp" width="480" alt="app dark cheque-book.default"></td>
</tr>
</table>

## hc / profit-and-loss.monthly-unsupported

SSIM 0.8119

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/profit-and-loss.monthly-unsupported.webp" width="480" alt="mock hc profit-and-loss.monthly-unsupported"></td>
<td><img src="app-captures/hc/profit-and-loss.monthly-unsupported.webp" width="480" alt="app hc profit-and-loss.monthly-unsupported"></td>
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

## light / payroll.features

SSIM 0.8124

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.features.webp" width="480" alt="mock light payroll.features"></td>
<td><img src="app-captures/light/payroll.features.webp" width="480" alt="app light payroll.features"></td>
</tr>
</table>

## light / setup.features

SSIM 0.8128

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.features.webp" width="480" alt="mock light setup.features"></td>
<td><img src="app-captures/light/setup.features.webp" width="480" alt="app light setup.features"></td>
</tr>
</table>

## dark / cheque-book.empty

SSIM 0.8129

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cheque-book.empty.webp" width="480" alt="mock dark cheque-book.empty"></td>
<td><img src="app-captures/dark/cheque-book.empty.webp" width="480" alt="app dark cheque-book.empty"></td>
</tr>
</table>

## light / backup.updates-reduced-motion

SSIM 0.8129

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.updates-reduced-motion.webp" width="480" alt="mock light backup.updates-reduced-motion"></td>
<td><img src="app-captures/light/backup.updates-reduced-motion.webp" width="480" alt="app light backup.updates-reduced-motion"></td>
</tr>
</table>

## light / masters.create-item

SSIM 0.8131

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.create-item.webp" width="480" alt="mock light masters.create-item"></td>
<td><img src="app-captures/light/masters.create-item.webp" width="480" alt="app light masters.create-item"></td>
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

## light / import.wizard-last-year

SSIM 0.8132

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.wizard-last-year.webp" width="480" alt="mock light import.wizard-last-year"></td>
<td><img src="app-captures/light/import.wizard-last-year.webp" width="480" alt="app light import.wizard-last-year"></td>
</tr>
</table>

## light / import.wizard-file-chosen

SSIM 0.8133

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.wizard-file-chosen.webp" width="480" alt="mock light import.wizard-file-chosen"></td>
<td><img src="app-captures/light/import.wizard-file-chosen.webp" width="480" alt="app light import.wizard-file-chosen"></td>
</tr>
</table>

## light / backup.updates-off

SSIM 0.8134

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.updates-off.webp" width="480" alt="mock light backup.updates-off"></td>
<td><img src="app-captures/light/backup.updates-off.webp" width="480" alt="app light backup.updates-off"></td>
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

## hc / cheque-book.print-refused

SSIM 0.8136

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cheque-book.print-refused.webp" width="480" alt="mock hc cheque-book.print-refused"></td>
<td><img src="app-captures/hc/cheque-book.print-refused.webp" width="480" alt="app hc cheque-book.print-refused"></td>
</tr>
</table>

## light / funds-flow.summary

SSIM 0.8137

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/funds-flow.summary.webp" width="480" alt="mock light funds-flow.summary"></td>
<td><img src="app-captures/light/funds-flow.summary.webp" width="480" alt="app light funds-flow.summary"></td>
</tr>
</table>

## light / day-book.altered-invoice

SSIM 0.8139

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/day-book.altered-invoice.webp" width="480" alt="mock light day-book.altered-invoice"></td>
<td><img src="app-captures/light/day-book.altered-invoice.webp" width="480" alt="app light day-book.altered-invoice"></td>
</tr>
</table>

## light / audit.unsupported

SSIM 0.8140

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/audit.unsupported.webp" width="480" alt="mock light audit.unsupported"></td>
<td><img src="app-captures/light/audit.unsupported.webp" width="480" alt="app light audit.unsupported"></td>
</tr>
</table>

## light / payroll.not-set

SSIM 0.8141

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.not-set.webp" width="480" alt="mock light payroll.not-set"></td>
<td><img src="app-captures/light/payroll.not-set.webp" width="480" alt="app light payroll.not-set"></td>
</tr>
</table>

## light / ai.home.loading-unnamed

SSIM 0.8142

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.home.loading-unnamed.webp" width="480" alt="mock light ai.home.loading-unnamed"></td>
<td><img src="app-captures/light/ai.home.loading-unnamed.webp" width="480" alt="app light ai.home.loading-unnamed"></td>
</tr>
</table>

## dark / payroll.features

SSIM 0.8149

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.features.webp" width="480" alt="mock dark payroll.features"></td>
<td><img src="app-captures/dark/payroll.features.webp" width="480" alt="app dark payroll.features"></td>
</tr>
</table>

## hc / payment.create-ledger

SSIM 0.8149

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payment.create-ledger.webp" width="480" alt="mock hc payment.create-ledger"></td>
<td><img src="app-captures/hc/payment.create-ledger.webp" width="480" alt="app hc payment.create-ledger"></td>
</tr>
</table>

## light / lan.stop-ask

SSIM 0.8150

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/lan.stop-ask.webp" width="480" alt="mock light lan.stop-ask"></td>
<td><img src="app-captures/light/lan.stop-ask.webp" width="480" alt="app light lan.stop-ask"></td>
</tr>
</table>

## dark / gst.recon-locked

SSIM 0.8151

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.recon-locked.webp" width="480" alt="mock dark gst.recon-locked"></td>
<td><img src="app-captures/dark/gst.recon-locked.webp" width="480" alt="app dark gst.recon-locked"></td>
</tr>
</table>

## light / bank.empty

SSIM 0.8152

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank.empty.webp" width="480" alt="mock light bank.empty"></td>
<td><img src="app-captures/light/bank.empty.webp" width="480" alt="app light bank.empty"></td>
</tr>
</table>

## light / backup.loading

SSIM 0.8152

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/backup.loading.webp" width="480" alt="mock light backup.loading"></td>
<td><img src="app-captures/light/backup.loading.webp" width="480" alt="app light backup.loading"></td>
</tr>
</table>

## hc / setup.keyboard

SSIM 0.8153

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.keyboard.webp" width="480" alt="mock hc setup.keyboard"></td>
<td><img src="app-captures/hc/setup.keyboard.webp" width="480" alt="app hc setup.keyboard"></td>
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

## light / gst.recon-locked

SSIM 0.8160

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.recon-locked.webp" width="480" alt="mock light gst.recon-locked"></td>
<td><img src="app-captures/light/gst.recon-locked.webp" width="480" alt="app light gst.recon-locked"></td>
</tr>
</table>

## hc / bank-chooser.default

SSIM 0.8162

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bank-chooser.default.webp" width="480" alt="mock hc bank-chooser.default"></td>
<td><img src="app-captures/hc/bank-chooser.default.webp" width="480" alt="app hc bank-chooser.default"></td>
</tr>
</table>

## dark / journal.discard-ask

SSIM 0.8163

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.discard-ask.webp" width="480" alt="mock dark journal.discard-ask"></td>
<td><img src="app-captures/dark/journal.discard-ask.webp" width="480" alt="app dark journal.discard-ask"></td>
</tr>
</table>

## dark / import.wizard-pulled

SSIM 0.8163

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.wizard-pulled.webp" width="480" alt="mock dark import.wizard-pulled"></td>
<td><img src="app-captures/dark/import.wizard-pulled.webp" width="480" alt="app dark import.wizard-pulled"></td>
</tr>
</table>

## dark / funds-flow.summary

SSIM 0.8170

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/funds-flow.summary.webp" width="480" alt="mock dark funds-flow.summary"></td>
<td><img src="app-captures/dark/funds-flow.summary.webp" width="480" alt="app dark funds-flow.summary"></td>
</tr>
</table>

## hc / security.vault-password

SSIM 0.8170

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.vault-password.webp" width="480" alt="mock hc security.vault-password"></td>
<td><img src="app-captures/hc/security.vault-password.webp" width="480" alt="app hc security.vault-password"></td>
</tr>
</table>

## hc / gst.recon-error

SSIM 0.8170

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.recon-error.webp" width="480" alt="mock hc gst.recon-error"></td>
<td><img src="app-captures/hc/gst.recon-error.webp" width="480" alt="app hc gst.recon-error"></td>
</tr>
</table>

## dark / cash-flow.summary

SSIM 0.8171

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cash-flow.summary.webp" width="480" alt="mock dark cash-flow.summary"></td>
<td><img src="app-captures/dark/cash-flow.summary.webp" width="480" alt="app dark cash-flow.summary"></td>
</tr>
</table>

## dark / masters.create-item

SSIM 0.8175

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.create-item.webp" width="480" alt="mock dark masters.create-item"></td>
<td><img src="app-captures/dark/masters.create-item.webp" width="480" alt="app dark masters.create-item"></td>
</tr>
</table>

## dark / security.user-alter

SSIM 0.8175

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.user-alter.webp" width="480" alt="mock dark security.user-alter"></td>
<td><img src="app-captures/dark/security.user-alter.webp" width="480" alt="app dark security.user-alter"></td>
</tr>
</table>

## light / import.wizard-pulled

SSIM 0.8175

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.wizard-pulled.webp" width="480" alt="mock light import.wizard-pulled"></td>
<td><img src="app-captures/light/import.wizard-pulled.webp" width="480" alt="app light import.wizard-pulled"></td>
</tr>
</table>

## light / setup.gstin-error

SSIM 0.8179

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.gstin-error.webp" width="480" alt="mock light setup.gstin-error"></td>
<td><img src="app-captures/light/setup.gstin-error.webp" width="480" alt="app light setup.gstin-error"></td>
</tr>
</table>

## dark / day-book.altered-invoice

SSIM 0.8179

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/day-book.altered-invoice.webp" width="480" alt="mock dark day-book.altered-invoice"></td>
<td><img src="app-captures/dark/day-book.altered-invoice.webp" width="480" alt="app dark day-book.altered-invoice"></td>
</tr>
</table>

## dark / setup.features

SSIM 0.8179

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.features.webp" width="480" alt="mock dark setup.features"></td>
<td><img src="app-captures/dark/setup.features.webp" width="480" alt="app dark setup.features"></td>
</tr>
</table>

## light / cash-flow.summary

SSIM 0.8180

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cash-flow.summary.webp" width="480" alt="mock light cash-flow.summary"></td>
<td><img src="app-captures/light/cash-flow.summary.webp" width="480" alt="app light cash-flow.summary"></td>
</tr>
</table>

## hc / security.change-password

SSIM 0.8183

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.change-password.webp" width="480" alt="mock hc security.change-password"></td>
<td><img src="app-captures/hc/security.change-password.webp" width="480" alt="app hc security.change-password"></td>
</tr>
</table>

## hc / security.encrypt

SSIM 0.8184

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.encrypt.webp" width="480" alt="mock hc security.encrypt"></td>
<td><img src="app-captures/hc/security.encrypt.webp" width="480" alt="app hc security.encrypt"></td>
</tr>
</table>

## light / cheque-register.default

SSIM 0.8185

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cheque-register.default.webp" width="480" alt="mock light cheque-register.default"></td>
<td><img src="app-captures/light/cheque-register.default.webp" width="480" alt="app light cheque-register.default"></td>
</tr>
</table>

## dark / setup.gstin-error

SSIM 0.8188

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.gstin-error.webp" width="480" alt="mock dark setup.gstin-error"></td>
<td><img src="app-captures/dark/setup.gstin-error.webp" width="480" alt="app dark setup.gstin-error"></td>
</tr>
</table>

## dark / cheque-register.default

SSIM 0.8189

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cheque-register.default.webp" width="480" alt="mock dark cheque-register.default"></td>
<td><img src="app-captures/dark/cheque-register.default.webp" width="480" alt="app dark cheque-register.default"></td>
</tr>
</table>

## hc / gst.gstr3b-unsupported

SSIM 0.8194

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.gstr3b-unsupported.webp" width="480" alt="mock hc gst.gstr3b-unsupported"></td>
<td><img src="app-captures/hc/gst.gstr3b-unsupported.webp" width="480" alt="app hc gst.gstr3b-unsupported"></td>
</tr>
</table>

## dark / lan.stop-ask

SSIM 0.8196

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/lan.stop-ask.webp" width="480" alt="mock dark lan.stop-ask"></td>
<td><img src="app-captures/dark/lan.stop-ask.webp" width="480" alt="app dark lan.stop-ask"></td>
</tr>
</table>

## dark / security.off

SSIM 0.8204

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.off.webp" width="480" alt="mock dark security.off"></td>
<td><img src="app-captures/dark/security.off.webp" width="480" alt="app dark security.off"></td>
</tr>
</table>

## light / security.off

SSIM 0.8205

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.off.webp" width="480" alt="mock light security.off"></td>
<td><img src="app-captures/light/security.off.webp" width="480" alt="app light security.off"></td>
</tr>
</table>

## light / security.user-alter

SSIM 0.8213

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.user-alter.webp" width="480" alt="mock light security.user-alter"></td>
<td><img src="app-captures/light/security.user-alter.webp" width="480" alt="app light security.user-alter"></td>
</tr>
</table>

## hc / setup.company-new

SSIM 0.8213

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.company-new.webp" width="480" alt="mock hc setup.company-new"></td>
<td><img src="app-captures/hc/setup.company-new.webp" width="480" alt="app hc setup.company-new"></td>
</tr>
</table>

## light / start.opening

SSIM 0.8218

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/start.opening.webp" width="480" alt="mock light start.opening"></td>
<td><img src="app-captures/light/start.opening.webp" width="480" alt="app light start.opening"></td>
</tr>
</table>

## dark / security.user-new

SSIM 0.8220

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.user-new.webp" width="480" alt="mock dark security.user-new"></td>
<td><img src="app-captures/dark/security.user-new.webp" width="480" alt="app dark security.user-new"></td>
</tr>
</table>

## light / budgets.empty

SSIM 0.8227

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budgets.empty.webp" width="480" alt="mock light budgets.empty"></td>
<td><img src="app-captures/light/budgets.empty.webp" width="480" alt="app light budgets.empty"></td>
</tr>
</table>

## dark / masters.empty

SSIM 0.8229

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.empty.webp" width="480" alt="mock dark masters.empty"></td>
<td><img src="app-captures/dark/masters.empty.webp" width="480" alt="app dark masters.empty"></td>
</tr>
</table>

## dark / masters.items-empty

SSIM 0.8229

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.items-empty.webp" width="480" alt="mock dark masters.items-empty"></td>
<td><img src="app-captures/dark/masters.items-empty.webp" width="480" alt="app dark masters.items-empty"></td>
</tr>
</table>

## hc / cheque-book.print-form

SSIM 0.8235

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/cheque-book.print-form.webp" width="480" alt="mock hc cheque-book.print-form"></td>
<td><img src="app-captures/hc/cheque-book.print-form.webp" width="480" alt="app hc cheque-book.print-form"></td>
</tr>
</table>

## dark / payroll.statutory-off

SSIM 0.8235

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.statutory-off.webp" width="480" alt="mock dark payroll.statutory-off"></td>
<td><img src="app-captures/dark/payroll.statutory-off.webp" width="480" alt="app dark payroll.statutory-off"></td>
</tr>
</table>

## hc / order-outstanding.preclosed

SSIM 0.8236

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/order-outstanding.preclosed.webp" width="480" alt="mock hc order-outstanding.preclosed"></td>
<td><img src="app-captures/hc/order-outstanding.preclosed.webp" width="480" alt="app hc order-outstanding.preclosed"></td>
</tr>
</table>

## light / start.switch

SSIM 0.8237

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/start.switch.webp" width="480" alt="mock light start.switch"></td>
<td><img src="app-captures/light/start.switch.webp" width="480" alt="app light start.switch"></td>
</tr>
</table>

## light / security.user-new

SSIM 0.8238

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.user-new.webp" width="480" alt="mock light security.user-new"></td>
<td><img src="app-captures/light/security.user-new.webp" width="480" alt="app light security.user-new"></td>
</tr>
</table>

## hc / start.recent

SSIM 0.8252

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/start.recent.webp" width="480" alt="mock hc start.recent"></td>
<td><img src="app-captures/hc/start.recent.webp" width="480" alt="app hc start.recent"></td>
</tr>
</table>

## dark / start.switch

SSIM 0.8252

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/start.switch.webp" width="480" alt="mock dark start.switch"></td>
<td><img src="app-captures/dark/start.switch.webp" width="480" alt="app dark start.switch"></td>
</tr>
</table>

## dark / budgets.empty

SSIM 0.8252

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budgets.empty.webp" width="480" alt="mock dark budgets.empty"></td>
<td><img src="app-captures/dark/budgets.empty.webp" width="480" alt="app dark budgets.empty"></td>
</tr>
</table>

## light / budgets.budget-form

SSIM 0.8253

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budgets.budget-form.webp" width="480" alt="mock light budgets.budget-form"></td>
<td><img src="app-captures/light/budgets.budget-form.webp" width="480" alt="app light budgets.budget-form"></td>
</tr>
</table>

## hc / lan.on

SSIM 0.8257

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/lan.on.webp" width="480" alt="mock hc lan.on"></td>
<td><img src="app-captures/hc/lan.on.webp" width="480" alt="app hc lan.on"></td>
</tr>
</table>

## hc / security.recover

SSIM 0.8259

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.recover.webp" width="480" alt="mock hc security.recover"></td>
<td><img src="app-captures/hc/security.recover.webp" width="480" alt="app hc security.recover"></td>
</tr>
</table>

## dark / home.loading-unnamed

SSIM 0.8260

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/home.loading-unnamed.webp" width="480" alt="mock dark home.loading-unnamed"></td>
<td><img src="app-captures/dark/home.loading-unnamed.webp" width="480" alt="app dark home.loading-unnamed"></td>
</tr>
</table>

## light / masters.empty

SSIM 0.8265

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.empty.webp" width="480" alt="mock light masters.empty"></td>
<td><img src="app-captures/light/masters.empty.webp" width="480" alt="app light masters.empty"></td>
</tr>
</table>

## hc / import.wizard-map-refused

SSIM 0.8267

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/import.wizard-map-refused.webp" width="480" alt="mock hc import.wizard-map-refused"></td>
<td><img src="app-captures/hc/import.wizard-map-refused.webp" width="480" alt="app hc import.wizard-map-refused"></td>
</tr>
</table>

## light / company.loading

SSIM 0.8268

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/company.loading.webp" width="480" alt="mock light company.loading"></td>
<td><img src="app-captures/light/company.loading.webp" width="480" alt="app light company.loading"></td>
</tr>
</table>

## hc / order-outstanding.purchase

SSIM 0.8269

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/order-outstanding.purchase.webp" width="480" alt="mock hc order-outstanding.purchase"></td>
<td><img src="app-captures/hc/order-outstanding.purchase.webp" width="480" alt="app hc order-outstanding.purchase"></td>
</tr>
</table>

## dark / budgets.budget-form

SSIM 0.8270

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budgets.budget-form.webp" width="480" alt="mock dark budgets.budget-form"></td>
<td><img src="app-captures/dark/budgets.budget-form.webp" width="480" alt="app dark budgets.budget-form"></td>
</tr>
</table>

## light / home.loading-unnamed

SSIM 0.8272

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/home.loading-unnamed.webp" width="480" alt="mock light home.loading-unnamed"></td>
<td><img src="app-captures/light/home.loading-unnamed.webp" width="480" alt="app light home.loading-unnamed"></td>
</tr>
</table>

## hc / lan.off

SSIM 0.8272

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/lan.off.webp" width="480" alt="mock hc lan.off"></td>
<td><img src="app-captures/hc/lan.off.webp" width="480" alt="app hc lan.off"></td>
</tr>
</table>

## light / masters.items-empty

SSIM 0.8272

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.items-empty.webp" width="480" alt="mock light masters.items-empty"></td>
<td><img src="app-captures/light/masters.items-empty.webp" width="480" alt="app light masters.items-empty"></td>
</tr>
</table>

## light / day-book.empty

SSIM 0.8276

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/day-book.empty.webp" width="480" alt="mock light day-book.empty"></td>
<td><img src="app-captures/light/day-book.empty.webp" width="480" alt="app light day-book.empty"></td>
</tr>
</table>

## light / ai.purchase-bill.choose

SSIM 0.8276

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.purchase-bill.choose.webp" width="480" alt="mock light ai.purchase-bill.choose"></td>
<td><img src="app-captures/light/ai.purchase-bill.choose.webp" width="480" alt="app light ai.purchase-bill.choose"></td>
</tr>
</table>

## light / masters.voucher-type-manual

SSIM 0.8279

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/masters.voucher-type-manual.webp" width="480" alt="mock light masters.voucher-type-manual"></td>
<td><img src="app-captures/light/masters.voucher-type-manual.webp" width="480" alt="app light masters.voucher-type-manual"></td>
</tr>
</table>

## hc / setup.welcome

SSIM 0.8280

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.welcome.webp" width="480" alt="mock hc setup.welcome"></td>
<td><img src="app-captures/hc/setup.welcome.webp" width="480" alt="app hc setup.welcome"></td>
</tr>
</table>

## dark / day-book.empty

SSIM 0.8281

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/day-book.empty.webp" width="480" alt="mock dark day-book.empty"></td>
<td><img src="app-captures/dark/day-book.empty.webp" width="480" alt="app dark day-book.empty"></td>
</tr>
</table>

## dark / masters.voucher-type-manual

SSIM 0.8292

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/masters.voucher-type-manual.webp" width="480" alt="mock dark masters.voucher-type-manual"></td>
<td><img src="app-captures/dark/masters.voucher-type-manual.webp" width="480" alt="app dark masters.voucher-type-manual"></td>
</tr>
</table>

## dark / company.loading

SSIM 0.8298

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/company.loading.webp" width="480" alt="mock dark company.loading"></td>
<td><img src="app-captures/dark/company.loading.webp" width="480" alt="app dark company.loading"></td>
</tr>
</table>

## hc / order-outstanding.sales

SSIM 0.8301

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/order-outstanding.sales.webp" width="480" alt="mock hc order-outstanding.sales"></td>
<td><img src="app-captures/hc/order-outstanding.sales.webp" width="480" alt="app hc order-outstanding.sales"></td>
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

## light / payroll.statutory-off

SSIM 0.8308

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.statutory-off.webp" width="480" alt="mock light payroll.statutory-off"></td>
<td><img src="app-captures/light/payroll.statutory-off.webp" width="480" alt="app light payroll.statutory-off"></td>
</tr>
</table>

## light / gst.recon-empty

SSIM 0.8316

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.recon-empty.webp" width="480" alt="mock light gst.recon-empty"></td>
<td><img src="app-captures/light/gst.recon-empty.webp" width="480" alt="app light gst.recon-empty"></td>
</tr>
</table>

## dark / gst.recon-empty

SSIM 0.8321

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.recon-empty.webp" width="480" alt="mock dark gst.recon-empty"></td>
<td><img src="app-captures/dark/gst.recon-empty.webp" width="480" alt="app dark gst.recon-empty"></td>
</tr>
</table>

## hc / lan.on-empty

SSIM 0.8346

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/lan.on-empty.webp" width="480" alt="mock hc lan.on-empty"></td>
<td><img src="app-captures/hc/lan.on-empty.webp" width="480" alt="app hc lan.on-empty"></td>
</tr>
</table>

## hc / payroll.not-maintained

SSIM 0.8357

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/payroll.not-maintained.webp" width="480" alt="mock hc payroll.not-maintained"></td>
<td><img src="app-captures/hc/payroll.not-maintained.webp" width="480" alt="app hc payroll.not-maintained"></td>
</tr>
</table>

## hc / hi.setup.welcome

SSIM 0.8360

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/hi.setup.welcome.webp" width="480" alt="mock hc hi.setup.welcome"></td>
<td><img src="app-captures/hc/hi.setup.welcome.webp" width="480" alt="app hc hi.setup.welcome"></td>
</tr>
</table>

## light / cheque-book.print-refused

SSIM 0.8368

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cheque-book.print-refused.webp" width="480" alt="mock light cheque-book.print-refused"></td>
<td><img src="app-captures/light/cheque-book.print-refused.webp" width="480" alt="app light cheque-book.print-refused"></td>
</tr>
</table>

## dark / cheque-book.print-refused

SSIM 0.8369

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cheque-book.print-refused.webp" width="480" alt="mock dark cheque-book.print-refused"></td>
<td><img src="app-captures/dark/cheque-book.print-refused.webp" width="480" alt="app dark cheque-book.print-refused"></td>
</tr>
</table>

## light / setup.company-new

SSIM 0.8382

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.company-new.webp" width="480" alt="mock light setup.company-new"></td>
<td><img src="app-captures/light/setup.company-new.webp" width="480" alt="app light setup.company-new"></td>
</tr>
</table>

## dark / setup.company-new

SSIM 0.8385

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.company-new.webp" width="480" alt="mock dark setup.company-new"></td>
<td><img src="app-captures/dark/setup.company-new.webp" width="480" alt="app dark setup.company-new"></td>
</tr>
</table>

## light / journal.forex-class-pick

SSIM 0.8396

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/journal.forex-class-pick.webp" width="480" alt="mock light journal.forex-class-pick"></td>
<td><img src="app-captures/light/journal.forex-class-pick.webp" width="480" alt="app light journal.forex-class-pick"></td>
</tr>
</table>

## hc / journal.forex-class-pick

SSIM 0.8403

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/journal.forex-class-pick.webp" width="480" alt="mock hc journal.forex-class-pick"></td>
<td><img src="app-captures/hc/journal.forex-class-pick.webp" width="480" alt="app hc journal.forex-class-pick"></td>
</tr>
</table>

## dark / security.vault-password

SSIM 0.8405

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.vault-password.webp" width="480" alt="mock dark security.vault-password"></td>
<td><img src="app-captures/dark/security.vault-password.webp" width="480" alt="app dark security.vault-password"></td>
</tr>
</table>

## dark / security.change-password

SSIM 0.8411

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.change-password.webp" width="480" alt="mock dark security.change-password"></td>
<td><img src="app-captures/dark/security.change-password.webp" width="480" alt="app dark security.change-password"></td>
</tr>
</table>

## light / security.vault-password

SSIM 0.8415

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.vault-password.webp" width="480" alt="mock light security.vault-password"></td>
<td><img src="app-captures/light/security.vault-password.webp" width="480" alt="app light security.vault-password"></td>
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

## dark / security.encrypt

SSIM 0.8417

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.encrypt.webp" width="480" alt="mock dark security.encrypt"></td>
<td><img src="app-captures/dark/security.encrypt.webp" width="480" alt="app dark security.encrypt"></td>
</tr>
</table>

## light / lan.on

SSIM 0.8423

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/lan.on.webp" width="480" alt="mock light lan.on"></td>
<td><img src="app-captures/light/lan.on.webp" width="480" alt="app light lan.on"></td>
</tr>
</table>

## light / cheque-book.print-form

SSIM 0.8424

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/cheque-book.print-form.webp" width="480" alt="mock light cheque-book.print-form"></td>
<td><img src="app-captures/light/cheque-book.print-form.webp" width="480" alt="app light cheque-book.print-form"></td>
</tr>
</table>

## light / security.change-password

SSIM 0.8425

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.change-password.webp" width="480" alt="mock light security.change-password"></td>
<td><img src="app-captures/light/security.change-password.webp" width="480" alt="app light security.change-password"></td>
</tr>
</table>

## light / security.encrypt

SSIM 0.8426

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.encrypt.webp" width="480" alt="mock light security.encrypt"></td>
<td><img src="app-captures/light/security.encrypt.webp" width="480" alt="app light security.encrypt"></td>
</tr>
</table>

## light / ai.purchase-bill.error

SSIM 0.8428

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai.purchase-bill.error.webp" width="480" alt="mock light ai.purchase-bill.error"></td>
<td><img src="app-captures/light/ai.purchase-bill.error.webp" width="480" alt="app light ai.purchase-bill.error"></td>
</tr>
</table>

## hc / voucher-type-pick.sales

SSIM 0.8434

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/voucher-type-pick.sales.webp" width="480" alt="mock hc voucher-type-pick.sales"></td>
<td><img src="app-captures/hc/voucher-type-pick.sales.webp" width="480" alt="app hc voucher-type-pick.sales"></td>
</tr>
</table>

## dark / cheque-book.print-form

SSIM 0.8436

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/cheque-book.print-form.webp" width="480" alt="mock dark cheque-book.print-form"></td>
<td><img src="app-captures/dark/cheque-book.print-form.webp" width="480" alt="app dark cheque-book.print-form"></td>
</tr>
</table>

## light / payment.create-ledger

SSIM 0.8439

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payment.create-ledger.webp" width="480" alt="mock light payment.create-ledger"></td>
<td><img src="app-captures/light/payment.create-ledger.webp" width="480" alt="app light payment.create-ledger"></td>
</tr>
</table>

## dark / payment.create-ledger

SSIM 0.8441

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payment.create-ledger.webp" width="480" alt="mock dark payment.create-ledger"></td>
<td><img src="app-captures/dark/payment.create-ledger.webp" width="480" alt="app dark payment.create-ledger"></td>
</tr>
</table>

## hc / review.empty

SSIM 0.8442

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/review.empty.webp" width="480" alt="mock hc review.empty"></td>
<td><img src="app-captures/hc/review.empty.webp" width="480" alt="app hc review.empty"></td>
</tr>
</table>

## dark / gst.recon-error

SSIM 0.8448

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.recon-error.webp" width="480" alt="mock dark gst.recon-error"></td>
<td><img src="app-captures/dark/gst.recon-error.webp" width="480" alt="app dark gst.recon-error"></td>
</tr>
</table>

## hc / security.unlock-wrong

SSIM 0.8450

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.unlock-wrong.webp" width="480" alt="mock hc security.unlock-wrong"></td>
<td><img src="app-captures/hc/security.unlock-wrong.webp" width="480" alt="app hc security.unlock-wrong"></td>
</tr>
</table>

## light / order-outstanding.preclosed

SSIM 0.8462

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/order-outstanding.preclosed.webp" width="480" alt="mock light order-outstanding.preclosed"></td>
<td><img src="app-captures/light/order-outstanding.preclosed.webp" width="480" alt="app light order-outstanding.preclosed"></td>
</tr>
</table>

## dark / lan.on

SSIM 0.8466

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/lan.on.webp" width="480" alt="mock dark lan.on"></td>
<td><img src="app-captures/dark/lan.on.webp" width="480" alt="app dark lan.on"></td>
</tr>
</table>

## dark / gst.gstr3b-unsupported

SSIM 0.8467

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.gstr3b-unsupported.webp" width="480" alt="mock dark gst.gstr3b-unsupported"></td>
<td><img src="app-captures/dark/gst.gstr3b-unsupported.webp" width="480" alt="app dark gst.gstr3b-unsupported"></td>
</tr>
</table>

## light / gst.gstr3b-unsupported

SSIM 0.8468

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.gstr3b-unsupported.webp" width="480" alt="mock light gst.gstr3b-unsupported"></td>
<td><img src="app-captures/light/gst.gstr3b-unsupported.webp" width="480" alt="app light gst.gstr3b-unsupported"></td>
</tr>
</table>

## dark / profit-and-loss.monthly-unsupported

SSIM 0.8469

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/profit-and-loss.monthly-unsupported.webp" width="480" alt="mock dark profit-and-loss.monthly-unsupported"></td>
<td><img src="app-captures/dark/profit-and-loss.monthly-unsupported.webp" width="480" alt="app dark profit-and-loss.monthly-unsupported"></td>
</tr>
</table>

## dark / journal.forex-class-pick

SSIM 0.8474

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/journal.forex-class-pick.webp" width="480" alt="mock dark journal.forex-class-pick"></td>
<td><img src="app-captures/dark/journal.forex-class-pick.webp" width="480" alt="app dark journal.forex-class-pick"></td>
</tr>
</table>

## hc / gst.gstr1-not-loaded

SSIM 0.8476

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.gstr1-not-loaded.webp" width="480" alt="mock hc gst.gstr1-not-loaded"></td>
<td><img src="app-captures/hc/gst.gstr1-not-loaded.webp" width="480" alt="app hc gst.gstr1-not-loaded"></td>
</tr>
</table>

## dark / order-outstanding.preclosed

SSIM 0.8477

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/order-outstanding.preclosed.webp" width="480" alt="mock dark order-outstanding.preclosed"></td>
<td><img src="app-captures/dark/order-outstanding.preclosed.webp" width="480" alt="app dark order-outstanding.preclosed"></td>
</tr>
</table>

## light / setup.keyboard

SSIM 0.8487

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.keyboard.webp" width="480" alt="mock light setup.keyboard"></td>
<td><img src="app-captures/light/setup.keyboard.webp" width="480" alt="app light setup.keyboard"></td>
</tr>
</table>

## hc / bills-pending.purchase

SSIM 0.8490

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bills-pending.purchase.webp" width="480" alt="mock hc bills-pending.purchase"></td>
<td><img src="app-captures/hc/bills-pending.purchase.webp" width="480" alt="app hc bills-pending.purchase"></td>
</tr>
</table>

## hc / ai-settings.off

SSIM 0.8492

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/ai-settings.off.webp" width="480" alt="mock hc ai-settings.off"></td>
<td><img src="app-captures/hc/ai-settings.off.webp" width="480" alt="app hc ai-settings.off"></td>
</tr>
</table>

## light / setup.welcome

SSIM 0.8492

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.welcome.webp" width="480" alt="mock light setup.welcome"></td>
<td><img src="app-captures/light/setup.welcome.webp" width="480" alt="app light setup.welcome"></td>
</tr>
</table>

## light / order-outstanding.purchase

SSIM 0.8493

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/order-outstanding.purchase.webp" width="480" alt="mock light order-outstanding.purchase"></td>
<td><img src="app-captures/light/order-outstanding.purchase.webp" width="480" alt="app light order-outstanding.purchase"></td>
</tr>
</table>

## light / gst.recon-error

SSIM 0.8497

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.recon-error.webp" width="480" alt="mock light gst.recon-error"></td>
<td><img src="app-captures/light/gst.recon-error.webp" width="480" alt="app light gst.recon-error"></td>
</tr>
</table>

## light / profit-and-loss.monthly-unsupported

SSIM 0.8497

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/profit-and-loss.monthly-unsupported.webp" width="480" alt="mock light profit-and-loss.monthly-unsupported"></td>
<td><img src="app-captures/light/profit-and-loss.monthly-unsupported.webp" width="480" alt="app light profit-and-loss.monthly-unsupported"></td>
</tr>
</table>

## hc / gst.gstr3b-not-loaded

SSIM 0.8498

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/gst.gstr3b-not-loaded.webp" width="480" alt="mock hc gst.gstr3b-not-loaded"></td>
<td><img src="app-captures/hc/gst.gstr3b-not-loaded.webp" width="480" alt="app hc gst.gstr3b-not-loaded"></td>
</tr>
</table>

## light / security.recover

SSIM 0.8500

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.recover.webp" width="480" alt="mock light security.recover"></td>
<td><img src="app-captures/light/security.recover.webp" width="480" alt="app light security.recover"></td>
</tr>
</table>

## hc / bills-pending.sales

SSIM 0.8501

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/bills-pending.sales.webp" width="480" alt="mock hc bills-pending.sales"></td>
<td><img src="app-captures/hc/bills-pending.sales.webp" width="480" alt="app hc bills-pending.sales"></td>
</tr>
</table>

## light / bank-chooser.default

SSIM 0.8501

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bank-chooser.default.webp" width="480" alt="mock light bank-chooser.default"></td>
<td><img src="app-captures/light/bank-chooser.default.webp" width="480" alt="app light bank-chooser.default"></td>
</tr>
</table>

## dark / setup.keyboard

SSIM 0.8505

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.keyboard.webp" width="480" alt="mock dark setup.keyboard"></td>
<td><img src="app-captures/dark/setup.keyboard.webp" width="480" alt="app dark setup.keyboard"></td>
</tr>
</table>

## dark / import.wizard-pull-cancelled

SSIM 0.8506

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.wizard-pull-cancelled.webp" width="480" alt="mock dark import.wizard-pull-cancelled"></td>
<td><img src="app-captures/dark/import.wizard-pull-cancelled.webp" width="480" alt="app dark import.wizard-pull-cancelled"></td>
</tr>
</table>

## hc / lan.joined

SSIM 0.8507

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/lan.joined.webp" width="480" alt="mock hc lan.joined"></td>
<td><img src="app-captures/hc/lan.joined.webp" width="480" alt="app hc lan.joined"></td>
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

## dark / order-outstanding.purchase

SSIM 0.8515

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/order-outstanding.purchase.webp" width="480" alt="mock dark order-outstanding.purchase"></td>
<td><img src="app-captures/dark/order-outstanding.purchase.webp" width="480" alt="app dark order-outstanding.purchase"></td>
</tr>
</table>

## dark / security.recover

SSIM 0.8519

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.recover.webp" width="480" alt="mock dark security.recover"></td>
<td><img src="app-captures/dark/security.recover.webp" width="480" alt="app dark security.recover"></td>
</tr>
</table>

## dark / lan.off

SSIM 0.8522

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/lan.off.webp" width="480" alt="mock dark lan.off"></td>
<td><img src="app-captures/dark/lan.off.webp" width="480" alt="app dark lan.off"></td>
</tr>
</table>

## light / order-outstanding.sales

SSIM 0.8524

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/order-outstanding.sales.webp" width="480" alt="mock light order-outstanding.sales"></td>
<td><img src="app-captures/light/order-outstanding.sales.webp" width="480" alt="app light order-outstanding.sales"></td>
</tr>
</table>

## hc / lan.join-unreachable

SSIM 0.8530

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/lan.join-unreachable.webp" width="480" alt="mock hc lan.join-unreachable"></td>
<td><img src="app-captures/hc/lan.join-unreachable.webp" width="480" alt="app hc lan.join-unreachable"></td>
</tr>
</table>

## light / lan.off

SSIM 0.8540

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/lan.off.webp" width="480" alt="mock light lan.off"></td>
<td><img src="app-captures/light/lan.off.webp" width="480" alt="app light lan.off"></td>
</tr>
</table>

## light / lan.on-empty

SSIM 0.8543

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/lan.on-empty.webp" width="480" alt="mock light lan.on-empty"></td>
<td><img src="app-captures/light/lan.on-empty.webp" width="480" alt="app light lan.on-empty"></td>
</tr>
</table>

## dark / setup.welcome

SSIM 0.8543

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.welcome.webp" width="480" alt="mock dark setup.welcome"></td>
<td><img src="app-captures/dark/setup.welcome.webp" width="480" alt="app dark setup.welcome"></td>
</tr>
</table>

## dark / order-outstanding.sales

SSIM 0.8545

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/order-outstanding.sales.webp" width="480" alt="mock dark order-outstanding.sales"></td>
<td><img src="app-captures/dark/order-outstanding.sales.webp" width="480" alt="app dark order-outstanding.sales"></td>
</tr>
</table>

## light / hi.setup.welcome

SSIM 0.8559

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/hi.setup.welcome.webp" width="480" alt="mock light hi.setup.welcome"></td>
<td><img src="app-captures/light/hi.setup.welcome.webp" width="480" alt="app light hi.setup.welcome"></td>
</tr>
</table>

## light / import.wizard-pull-cancelled

SSIM 0.8560

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.wizard-pull-cancelled.webp" width="480" alt="mock light import.wizard-pull-cancelled"></td>
<td><img src="app-captures/light/import.wizard-pull-cancelled.webp" width="480" alt="app light import.wizard-pull-cancelled"></td>
</tr>
</table>

## dark / import.wizard-map-refused

SSIM 0.8569

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/import.wizard-map-refused.webp" width="480" alt="mock dark import.wizard-map-refused"></td>
<td><img src="app-captures/dark/import.wizard-map-refused.webp" width="480" alt="app dark import.wizard-map-refused"></td>
</tr>
</table>

## dark / lan.on-empty

SSIM 0.8571

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/lan.on-empty.webp" width="480" alt="mock dark lan.on-empty"></td>
<td><img src="app-captures/dark/lan.on-empty.webp" width="480" alt="app dark lan.on-empty"></td>
</tr>
</table>

## hc / lan.join-wrong-code

SSIM 0.8577

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/lan.join-wrong-code.webp" width="480" alt="mock hc lan.join-wrong-code"></td>
<td><img src="app-captures/hc/lan.join-wrong-code.webp" width="480" alt="app hc lan.join-wrong-code"></td>
</tr>
</table>

## hc / setup.backup

SSIM 0.8584

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.backup.webp" width="480" alt="mock hc setup.backup"></td>
<td><img src="app-captures/hc/setup.backup.webp" width="480" alt="app hc setup.backup"></td>
</tr>
</table>

## dark / start.recent

SSIM 0.8596

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/start.recent.webp" width="480" alt="mock dark start.recent"></td>
<td><img src="app-captures/dark/start.recent.webp" width="480" alt="app dark start.recent"></td>
</tr>
</table>

## dark / hi.setup.welcome

SSIM 0.8600

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/hi.setup.welcome.webp" width="480" alt="mock dark hi.setup.welcome"></td>
<td><img src="app-captures/dark/hi.setup.welcome.webp" width="480" alt="app dark hi.setup.welcome"></td>
</tr>
</table>

## light / import.wizard-map-refused

SSIM 0.8603

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/import.wizard-map-refused.webp" width="480" alt="mock light import.wizard-map-refused"></td>
<td><img src="app-captures/light/import.wizard-map-refused.webp" width="480" alt="app light import.wizard-map-refused"></td>
</tr>
</table>

## light / start.recent

SSIM 0.8608

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/start.recent.webp" width="480" alt="mock light start.recent"></td>
<td><img src="app-captures/light/start.recent.webp" width="480" alt="app light start.recent"></td>
</tr>
</table>

## hc / setup.rail

SSIM 0.8610

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.rail.webp" width="480" alt="mock hc setup.rail"></td>
<td><img src="app-captures/hc/setup.rail.webp" width="480" alt="app hc setup.rail"></td>
</tr>
</table>

## light / voucher-type-pick.sales

SSIM 0.8619

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/voucher-type-pick.sales.webp" width="480" alt="mock light voucher-type-pick.sales"></td>
<td><img src="app-captures/light/voucher-type-pick.sales.webp" width="480" alt="app light voucher-type-pick.sales"></td>
</tr>
</table>

## light / gst.gstr3b-not-loaded

SSIM 0.8623

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.gstr3b-not-loaded.webp" width="480" alt="mock light gst.gstr3b-not-loaded"></td>
<td><img src="app-captures/light/gst.gstr3b-not-loaded.webp" width="480" alt="app light gst.gstr3b-not-loaded"></td>
</tr>
</table>

## light / gst.gstr1-not-loaded

SSIM 0.8627

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/gst.gstr1-not-loaded.webp" width="480" alt="mock light gst.gstr1-not-loaded"></td>
<td><img src="app-captures/light/gst.gstr1-not-loaded.webp" width="480" alt="app light gst.gstr1-not-loaded"></td>
</tr>
</table>

## dark / gst.gstr3b-not-loaded

SSIM 0.8637

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.gstr3b-not-loaded.webp" width="480" alt="mock dark gst.gstr3b-not-loaded"></td>
<td><img src="app-captures/dark/gst.gstr3b-not-loaded.webp" width="480" alt="app dark gst.gstr3b-not-loaded"></td>
</tr>
</table>

## dark / gst.gstr1-not-loaded

SSIM 0.8639

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/gst.gstr1-not-loaded.webp" width="480" alt="mock dark gst.gstr1-not-loaded"></td>
<td><img src="app-captures/dark/gst.gstr1-not-loaded.webp" width="480" alt="app dark gst.gstr1-not-loaded"></td>
</tr>
</table>

## dark / payroll.not-maintained

SSIM 0.8641

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/payroll.not-maintained.webp" width="480" alt="mock dark payroll.not-maintained"></td>
<td><img src="app-captures/dark/payroll.not-maintained.webp" width="480" alt="app dark payroll.not-maintained"></td>
</tr>
</table>

## light / lan.joined

SSIM 0.8645

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/lan.joined.webp" width="480" alt="mock light lan.joined"></td>
<td><img src="app-captures/light/lan.joined.webp" width="480" alt="app light lan.joined"></td>
</tr>
</table>

## light / payroll.not-maintained

SSIM 0.8658

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/payroll.not-maintained.webp" width="480" alt="mock light payroll.not-maintained"></td>
<td><img src="app-captures/light/payroll.not-maintained.webp" width="480" alt="app light payroll.not-maintained"></td>
</tr>
</table>

## dark / review.empty

SSIM 0.8660

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/review.empty.webp" width="480" alt="mock dark review.empty"></td>
<td><img src="app-captures/dark/review.empty.webp" width="480" alt="app dark review.empty"></td>
</tr>
</table>

## light / review.empty

SSIM 0.8660

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/review.empty.webp" width="480" alt="mock light review.empty"></td>
<td><img src="app-captures/light/review.empty.webp" width="480" alt="app light review.empty"></td>
</tr>
</table>

## dark / voucher-type-pick.sales

SSIM 0.8660

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/voucher-type-pick.sales.webp" width="480" alt="mock dark voucher-type-pick.sales"></td>
<td><img src="app-captures/dark/voucher-type-pick.sales.webp" width="480" alt="app dark voucher-type-pick.sales"></td>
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

## dark / lan.joined

SSIM 0.8665

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/lan.joined.webp" width="480" alt="mock dark lan.joined"></td>
<td><img src="app-captures/dark/lan.joined.webp" width="480" alt="app dark lan.joined"></td>
</tr>
</table>

## hc / security.sign-in-wrong

SSIM 0.8675

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.sign-in-wrong.webp" width="480" alt="mock hc security.sign-in-wrong"></td>
<td><img src="app-captures/hc/security.sign-in-wrong.webp" width="480" alt="app hc security.sign-in-wrong"></td>
</tr>
</table>

## light / ai-settings.off

SSIM 0.8675

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/ai-settings.off.webp" width="480" alt="mock light ai-settings.off"></td>
<td><img src="app-captures/light/ai-settings.off.webp" width="480" alt="app light ai-settings.off"></td>
</tr>
</table>

## light / bills-pending.purchase

SSIM 0.8682

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bills-pending.purchase.webp" width="480" alt="mock light bills-pending.purchase"></td>
<td><img src="app-captures/light/bills-pending.purchase.webp" width="480" alt="app light bills-pending.purchase"></td>
</tr>
</table>

## light / setup.backup

SSIM 0.8685

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.backup.webp" width="480" alt="mock light setup.backup"></td>
<td><img src="app-captures/light/setup.backup.webp" width="480" alt="app light setup.backup"></td>
</tr>
</table>

## light / bills-pending.sales

SSIM 0.8693

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/bills-pending.sales.webp" width="480" alt="mock light bills-pending.sales"></td>
<td><img src="app-captures/light/bills-pending.sales.webp" width="480" alt="app light bills-pending.sales"></td>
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

## hc / budget-list.default

SSIM 0.8703

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budget-list.default.webp" width="480" alt="mock hc budget-list.default"></td>
<td><img src="app-captures/hc/budget-list.default.webp" width="480" alt="app hc budget-list.default"></td>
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

## hc / start.switch-empty

SSIM 0.8714

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/start.switch-empty.webp" width="480" alt="mock hc start.switch-empty"></td>
<td><img src="app-captures/hc/start.switch-empty.webp" width="480" alt="app hc start.switch-empty"></td>
</tr>
</table>

## dark / setup.backup

SSIM 0.8727

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.backup.webp" width="480" alt="mock dark setup.backup"></td>
<td><img src="app-captures/dark/setup.backup.webp" width="480" alt="app dark setup.backup"></td>
</tr>
</table>

## hc / setup.done

SSIM 0.8729

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/setup.done.webp" width="480" alt="mock hc setup.done"></td>
<td><img src="app-captures/hc/setup.done.webp" width="480" alt="app hc setup.done"></td>
</tr>
</table>

## hc / lan.join-sign-in-wrong

SSIM 0.8731

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/lan.join-sign-in-wrong.webp" width="480" alt="mock hc lan.join-sign-in-wrong"></td>
<td><img src="app-captures/hc/lan.join-sign-in-wrong.webp" width="480" alt="app hc lan.join-sign-in-wrong"></td>
</tr>
</table>

## hc / budget-list.empty

SSIM 0.8733

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/budget-list.empty.webp" width="480" alt="mock hc budget-list.empty"></td>
<td><img src="app-captures/hc/budget-list.empty.webp" width="480" alt="app hc budget-list.empty"></td>
</tr>
</table>

## light / lan.join-unreachable

SSIM 0.8740

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/lan.join-unreachable.webp" width="480" alt="mock light lan.join-unreachable"></td>
<td><img src="app-captures/light/lan.join-unreachable.webp" width="480" alt="app light lan.join-unreachable"></td>
</tr>
</table>

## light / security.unlock-wrong

SSIM 0.8751

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.unlock-wrong.webp" width="480" alt="mock light security.unlock-wrong"></td>
<td><img src="app-captures/light/security.unlock-wrong.webp" width="480" alt="app light security.unlock-wrong"></td>
</tr>
</table>

## hc / security.unlock

SSIM 0.8758

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.unlock.webp" width="480" alt="mock hc security.unlock"></td>
<td><img src="app-captures/hc/security.unlock.webp" width="480" alt="app hc security.unlock"></td>
</tr>
</table>

## light / setup.rail

SSIM 0.8768

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.rail.webp" width="480" alt="mock light setup.rail"></td>
<td><img src="app-captures/light/setup.rail.webp" width="480" alt="app light setup.rail"></td>
</tr>
</table>

## dark / lan.join-unreachable

SSIM 0.8776

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/lan.join-unreachable.webp" width="480" alt="mock dark lan.join-unreachable"></td>
<td><img src="app-captures/dark/lan.join-unreachable.webp" width="480" alt="app dark lan.join-unreachable"></td>
</tr>
</table>

## hc / lan.join-connecting

SSIM 0.8780

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/lan.join-connecting.webp" width="480" alt="mock hc lan.join-connecting"></td>
<td><img src="app-captures/hc/lan.join-connecting.webp" width="480" alt="app hc lan.join-connecting"></td>
</tr>
</table>

## hc / security.sign-in

SSIM 0.8782

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/security.sign-in.webp" width="480" alt="mock hc security.sign-in"></td>
<td><img src="app-captures/hc/security.sign-in.webp" width="480" alt="app hc security.sign-in"></td>
</tr>
</table>

## light / lan.join-wrong-code

SSIM 0.8796

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/lan.join-wrong-code.webp" width="480" alt="mock light lan.join-wrong-code"></td>
<td><img src="app-captures/light/lan.join-wrong-code.webp" width="480" alt="app light lan.join-wrong-code"></td>
</tr>
</table>

## dark / security.unlock-wrong

SSIM 0.8797

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.unlock-wrong.webp" width="480" alt="mock dark security.unlock-wrong"></td>
<td><img src="app-captures/dark/security.unlock-wrong.webp" width="480" alt="app dark security.unlock-wrong"></td>
</tr>
</table>

## dark / start.switch-empty

SSIM 0.8812

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/start.switch-empty.webp" width="480" alt="mock dark start.switch-empty"></td>
<td><img src="app-captures/dark/start.switch-empty.webp" width="480" alt="app dark start.switch-empty"></td>
</tr>
</table>

## dark / setup.rail

SSIM 0.8813

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.rail.webp" width="480" alt="mock dark setup.rail"></td>
<td><img src="app-captures/dark/setup.rail.webp" width="480" alt="app dark setup.rail"></td>
</tr>
</table>

## light / start.switch-empty

SSIM 0.8823

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/start.switch-empty.webp" width="480" alt="mock light start.switch-empty"></td>
<td><img src="app-captures/light/start.switch-empty.webp" width="480" alt="app light start.switch-empty"></td>
</tr>
</table>

## dark / lan.join-wrong-code

SSIM 0.8833

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/lan.join-wrong-code.webp" width="480" alt="mock dark lan.join-wrong-code"></td>
<td><img src="app-captures/dark/lan.join-wrong-code.webp" width="480" alt="app dark lan.join-wrong-code"></td>
</tr>
</table>

## light / budget-list.default

SSIM 0.8869

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budget-list.default.webp" width="480" alt="mock light budget-list.default"></td>
<td><img src="app-captures/light/budget-list.default.webp" width="480" alt="app light budget-list.default"></td>
</tr>
</table>

## dark / budget-list.default

SSIM 0.8884

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budget-list.default.webp" width="480" alt="mock dark budget-list.default"></td>
<td><img src="app-captures/dark/budget-list.default.webp" width="480" alt="app dark budget-list.default"></td>
</tr>
</table>

## light / security.sign-in-wrong

SSIM 0.8918

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.sign-in-wrong.webp" width="480" alt="mock light security.sign-in-wrong"></td>
<td><img src="app-captures/light/security.sign-in-wrong.webp" width="480" alt="app light security.sign-in-wrong"></td>
</tr>
</table>

## light / lan.join-sign-in-wrong

SSIM 0.8926

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/lan.join-sign-in-wrong.webp" width="480" alt="mock light lan.join-sign-in-wrong"></td>
<td><img src="app-captures/light/lan.join-sign-in-wrong.webp" width="480" alt="app light lan.join-sign-in-wrong"></td>
</tr>
</table>

## light / lan.join-connecting

SSIM 0.8929

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/lan.join-connecting.webp" width="480" alt="mock light lan.join-connecting"></td>
<td><img src="app-captures/light/lan.join-connecting.webp" width="480" alt="app light lan.join-connecting"></td>
</tr>
</table>

## hc / lan.join-sign-in

SSIM 0.8945

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/lan.join-sign-in.webp" width="480" alt="mock hc lan.join-sign-in"></td>
<td><img src="app-captures/hc/lan.join-sign-in.webp" width="480" alt="app hc lan.join-sign-in"></td>
</tr>
</table>

## hc / lan.join

SSIM 0.8946

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/hc/lan.join.webp" width="480" alt="mock hc lan.join"></td>
<td><img src="app-captures/hc/lan.join.webp" width="480" alt="app hc lan.join"></td>
</tr>
</table>

## light / security.unlock

SSIM 0.8947

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.unlock.webp" width="480" alt="mock light security.unlock"></td>
<td><img src="app-captures/light/security.unlock.webp" width="480" alt="app light security.unlock"></td>
</tr>
</table>

## dark / lan.join-sign-in-wrong

SSIM 0.8952

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/lan.join-sign-in-wrong.webp" width="480" alt="mock dark lan.join-sign-in-wrong"></td>
<td><img src="app-captures/dark/lan.join-sign-in-wrong.webp" width="480" alt="app dark lan.join-sign-in-wrong"></td>
</tr>
</table>

## dark / security.sign-in-wrong

SSIM 0.8952

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.sign-in-wrong.webp" width="480" alt="mock dark security.sign-in-wrong"></td>
<td><img src="app-captures/dark/security.sign-in-wrong.webp" width="480" alt="app dark security.sign-in-wrong"></td>
</tr>
</table>

## dark / lan.join-connecting

SSIM 0.8954

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/lan.join-connecting.webp" width="480" alt="mock dark lan.join-connecting"></td>
<td><img src="app-captures/dark/lan.join-connecting.webp" width="480" alt="app dark lan.join-connecting"></td>
</tr>
</table>

## light / security.sign-in

SSIM 0.8961

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/security.sign-in.webp" width="480" alt="mock light security.sign-in"></td>
<td><img src="app-captures/light/security.sign-in.webp" width="480" alt="app light security.sign-in"></td>
</tr>
</table>

## dark / security.unlock

SSIM 0.8963

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.unlock.webp" width="480" alt="mock dark security.unlock"></td>
<td><img src="app-captures/dark/security.unlock.webp" width="480" alt="app dark security.unlock"></td>
</tr>
</table>

## dark / security.sign-in

SSIM 0.8964

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/security.sign-in.webp" width="480" alt="mock dark security.sign-in"></td>
<td><img src="app-captures/dark/security.sign-in.webp" width="480" alt="app dark security.sign-in"></td>
</tr>
</table>

## light / setup.done

SSIM 0.8977

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/setup.done.webp" width="480" alt="mock light setup.done"></td>
<td><img src="app-captures/light/setup.done.webp" width="480" alt="app light setup.done"></td>
</tr>
</table>

## dark / budget-list.empty

SSIM 0.8981

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/budget-list.empty.webp" width="480" alt="mock dark budget-list.empty"></td>
<td><img src="app-captures/dark/budget-list.empty.webp" width="480" alt="app dark budget-list.empty"></td>
</tr>
</table>

## dark / setup.done

SSIM 0.9007

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/setup.done.webp" width="480" alt="mock dark setup.done"></td>
<td><img src="app-captures/dark/setup.done.webp" width="480" alt="app dark setup.done"></td>
</tr>
</table>

## light / budget-list.empty

SSIM 0.9020

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/budget-list.empty.webp" width="480" alt="mock light budget-list.empty"></td>
<td><img src="app-captures/light/budget-list.empty.webp" width="480" alt="app light budget-list.empty"></td>
</tr>
</table>

## light / lan.join

SSIM 0.9079

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/lan.join.webp" width="480" alt="mock light lan.join"></td>
<td><img src="app-captures/light/lan.join.webp" width="480" alt="app light lan.join"></td>
</tr>
</table>

## light / lan.join-sign-in

SSIM 0.9085

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/light/lan.join-sign-in.webp" width="480" alt="mock light lan.join-sign-in"></td>
<td><img src="app-captures/light/lan.join-sign-in.webp" width="480" alt="app light lan.join-sign-in"></td>
</tr>
</table>

## dark / lan.join

SSIM 0.9097

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/lan.join.webp" width="480" alt="mock dark lan.join"></td>
<td><img src="app-captures/dark/lan.join.webp" width="480" alt="app dark lan.join"></td>
</tr>
</table>

## dark / lan.join-sign-in

SSIM 0.9103

<table>
<tr><th>Mock</th><th>App</th></tr>
<tr>
<td><img src="mock-v2/captures/states/dark/lan.join-sign-in.webp" width="480" alt="mock dark lan.join-sign-in"></td>
<td><img src="app-captures/dark/lan.join-sign-in.webp" width="480" alt="app dark lan.join-sign-in"></td>
</tr>
</table>

## Mock states with no app capture yet

### light (105)

- `ai.ask.loading`
- `ask.result`
- `ask.loading`
- `ask.low-confidence`
- `ask.unsupported`
- `ask.offline-ai`
- `sales-invoice.alter-cash-credit`
- `sales-invoice.cash-buyer`
- `sales-invoice.alter-tcs`
- `purchase-bill.choose`
- `purchase-bill.ledger-lines`
- `purchase-bill.rejected`
- `purchase-bill.reading`
- `purchase-bill.proposal`
- `purchase-bill.low-confidence`
- `purchase-bill.mismatch`
- `purchase-bill.duplicate`
- `purchase-bill.offline-ai`
- `purchase-bill.cloud-consent`
- `purchase-bill.error`
- `purchase-bill.accepted`
- `quick-entry.proposal`
- `quick-entry.hinglish`
- `quick-entry.unknown-ledger`
- `quick-entry.loading`
- `quick-entry.rejected`
- `payment.double-entry`
- `payment.cost-category-pick`
- `payment.bank-instrument`
- `payment.bank-no-mode`
- `balance-sheet.voucher-debit-irn`
- `balance-sheet.voucher-debit-irn-recorded`
- `balance-sheet.voucher-debit-ewb-refused`
- `balance-sheet.voucher-debit-goods`
- `hi.balance-sheet.voucher-debit-irn-recorded`
- `einvoice.debit-note`
- `hi.einvoice.debit-note`
- `day-book.altered`
- `bank.suggested-ledger`
- `masters.suggested-ledger`
- `profit-and-loss.print-error`
- `gst.gstr1-failed`
- `audit.failed`
- `gst.gstr1-unsupported`
- `import.wizard-file-reading`
- `debit-note.customer`
- `debit-note.customer-print`
- `gst.gstr1-customer-debit`
- `hi.debit-note.customer`
- `contra.bank-details`
- `profit-and-loss.monthly`
- `profit-and-loss.print-send-failed`
- `profit-and-loss.print-no-printer`
- `stock-summary.item-refused`
- `stock-summary.auto-column`
- `stock-summary.methods`
- `stock-summary.methods-refused`
- `hi.stock-summary.methods`
- `ca.sheet-bank-no-type`
- `start.groups`
- `hi.start.groups`
- `start.group-delete-ask`
- `hi.start.group-delete-ask`
- `group.create`
- `hi.group.create`
- `group.create-one`
- `hi.group.create-one`
- `group.create-same-name`
- `hi.group.create-same-name`
- `group.create-early`
- `hi.group.create-early`
- `group.alter`
- `hi.group.alter`
- `group.alter-two`
- `hi.group.alter-two`
- `group.trial-balance`
- `hi.group.trial-balance`
- `group.balance-sheet`
- `hi.group.balance-sheet`
- `group.profit-loss`
- `hi.group.profit-loss`
- `group.auto-column`
- `hi.group.auto-column`
- `group.auto-column-member`
- `hi.group.auto-column-member`
- `group.trial-balance-by-member`
- `hi.group.trial-balance-by-member`
- `group.balance-sheet-by-member`
- `hi.group.balance-sheet-by-member`
- `group.profit-loss-by-member`
- `hi.group.profit-loss-by-member`
- `group.member-refused`
- `hi.group.member-refused`
- `group.print-refused`
- `hi.group.print-refused`
- `group.exported`
- `hi.group.exported`
- `group.period`
- `group.period-refused`
- `group.period-refused-member`
- `start.switch-groups`
- `hi.group.period`
- `hi.group.period-refused`
- `hi.group.period-refused-member`
- `hi.start.switch-groups`

### dark (107)

- `ai.ask.loading`
- `ask.result`
- `ask.loading`
- `ask.low-confidence`
- `ask.unsupported`
- `ask.offline-ai`
- `sales-invoice.alter-cash-credit`
- `sales-invoice.cash-buyer`
- `sales-invoice.alter-tcs`
- `purchase-bill.choose`
- `purchase-bill.ledger-lines`
- `purchase-bill.rejected`
- `purchase-bill.reading`
- `purchase-bill.proposal`
- `purchase-bill.low-confidence`
- `purchase-bill.mismatch`
- `purchase-bill.duplicate`
- `purchase-bill.offline-ai`
- `purchase-bill.cloud-consent`
- `purchase-bill.error`
- `purchase-bill.accepted`
- `quick-entry.proposal`
- `quick-entry.hinglish`
- `quick-entry.unknown-ledger`
- `quick-entry.loading`
- `quick-entry.rejected`
- `payment.double-entry`
- `payment.cost-category-pick`
- `payment.bank-instrument`
- `payment.bank-no-mode`
- `payment.advance-tds-gst`
- `balance-sheet.voucher-debit-irn`
- `balance-sheet.voucher-debit-irn-recorded`
- `balance-sheet.voucher-debit-ewb-refused`
- `balance-sheet.voucher-debit-goods`
- `hi.balance-sheet.voucher-debit-irn-recorded`
- `einvoice.debit-note`
- `hi.einvoice.debit-note`
- `day-book.altered`
- `bank.suggested-ledger`
- `masters.suggested-ledger`
- `profit-and-loss.print-error`
- `gst.gstr1-failed`
- `audit.failed`
- `gst.gstr1-unsupported`
- `import.wizard-file-reading`
- `debit-note.customer`
- `debit-note.customer-print`
- `gst.gstr1-customer-debit`
- `hi.debit-note.customer`
- `contra.bank-details`
- `profit-and-loss.monthly`
- `profit-and-loss.print-sent`
- `profit-and-loss.print-send-failed`
- `profit-and-loss.print-no-printer`
- `stock-summary.item-refused`
- `stock-summary.auto-column`
- `stock-summary.methods`
- `stock-summary.methods-refused`
- `hi.stock-summary.methods`
- `ca.sheet-bank-no-type`
- `start.groups`
- `hi.start.groups`
- `start.group-delete-ask`
- `hi.start.group-delete-ask`
- `group.create`
- `hi.group.create`
- `group.create-one`
- `hi.group.create-one`
- `group.create-same-name`
- `hi.group.create-same-name`
- `group.create-early`
- `hi.group.create-early`
- `group.alter`
- `hi.group.alter`
- `group.alter-two`
- `hi.group.alter-two`
- `group.trial-balance`
- `hi.group.trial-balance`
- `group.balance-sheet`
- `hi.group.balance-sheet`
- `group.profit-loss`
- `hi.group.profit-loss`
- `group.auto-column`
- `hi.group.auto-column`
- `group.auto-column-member`
- `hi.group.auto-column-member`
- `group.trial-balance-by-member`
- `hi.group.trial-balance-by-member`
- `group.balance-sheet-by-member`
- `hi.group.balance-sheet-by-member`
- `group.profit-loss-by-member`
- `hi.group.profit-loss-by-member`
- `group.member-refused`
- `hi.group.member-refused`
- `group.print-refused`
- `hi.group.print-refused`
- `group.exported`
- `hi.group.exported`
- `group.period`
- `group.period-refused`
- `group.period-refused-member`
- `start.switch-groups`
- `hi.group.period`
- `hi.group.period-refused`
- `hi.group.period-refused-member`
- `hi.start.switch-groups`

### hc (107)

- `ai.ask.loading`
- `ask.result`
- `ask.loading`
- `ask.low-confidence`
- `ask.unsupported`
- `ask.offline-ai`
- `sales-invoice.alter-cash-credit`
- `sales-invoice.cash-buyer`
- `sales-invoice.alter-tcs`
- `purchase-bill.choose`
- `purchase-bill.ledger-lines`
- `purchase-bill.rejected`
- `purchase-bill.reading`
- `purchase-bill.proposal`
- `purchase-bill.low-confidence`
- `purchase-bill.mismatch`
- `purchase-bill.duplicate`
- `purchase-bill.offline-ai`
- `purchase-bill.cloud-consent`
- `purchase-bill.error`
- `purchase-bill.accepted`
- `quick-entry.proposal`
- `quick-entry.hinglish`
- `quick-entry.unknown-ledger`
- `quick-entry.loading`
- `quick-entry.rejected`
- `payment.double-entry`
- `payment.cost-category-pick`
- `payment.bank-instrument`
- `payment.bank-no-mode`
- `payment.advance-tds-gst`
- `balance-sheet.voucher-debit-irn`
- `balance-sheet.voucher-debit-irn-recorded`
- `balance-sheet.voucher-debit-ewb-refused`
- `balance-sheet.voucher-debit-goods`
- `hi.balance-sheet.voucher-debit-irn-recorded`
- `einvoice.debit-note`
- `hi.einvoice.debit-note`
- `day-book.altered`
- `bank.suggested-ledger`
- `masters.suggested-ledger`
- `profit-and-loss.print-error`
- `gst.gstr1-failed`
- `audit.failed`
- `gst.gstr1-unsupported`
- `import.wizard-file-reading`
- `debit-note.customer`
- `debit-note.customer-print`
- `gst.gstr1-customer-debit`
- `hi.debit-note.customer`
- `contra.bank-details`
- `profit-and-loss.monthly`
- `profit-and-loss.print-sent`
- `profit-and-loss.print-send-failed`
- `profit-and-loss.print-no-printer`
- `stock-summary.item-refused`
- `stock-summary.auto-column`
- `stock-summary.methods`
- `stock-summary.methods-refused`
- `hi.stock-summary.methods`
- `ca.sheet-bank-no-type`
- `start.groups`
- `hi.start.groups`
- `start.group-delete-ask`
- `hi.start.group-delete-ask`
- `group.create`
- `hi.group.create`
- `group.create-one`
- `hi.group.create-one`
- `group.create-same-name`
- `hi.group.create-same-name`
- `group.create-early`
- `hi.group.create-early`
- `group.alter`
- `hi.group.alter`
- `group.alter-two`
- `hi.group.alter-two`
- `group.trial-balance`
- `hi.group.trial-balance`
- `group.balance-sheet`
- `hi.group.balance-sheet`
- `group.profit-loss`
- `hi.group.profit-loss`
- `group.auto-column`
- `hi.group.auto-column`
- `group.auto-column-member`
- `hi.group.auto-column-member`
- `group.trial-balance-by-member`
- `hi.group.trial-balance-by-member`
- `group.balance-sheet-by-member`
- `hi.group.balance-sheet-by-member`
- `group.profit-loss-by-member`
- `hi.group.profit-loss-by-member`
- `group.member-refused`
- `hi.group.member-refused`
- `group.print-refused`
- `hi.group.print-refused`
- `group.exported`
- `hi.group.exported`
- `group.period`
- `group.period-refused`
- `group.period-refused-member`
- `start.switch-groups`
- `hi.group.period`
- `hi.group.period-refused`
- `hi.group.period-refused-member`
- `hi.start.switch-groups`

## App captures with no mock capture

- `light/bank.create-voucher-tds-refused`
- `light/bank.create-voucher-tds`
- `light/payment.advance-tds-gst-missing`
- `light/payroll.employee-claims`
- `light/payroll.employee-previous`
- `light/payroll.salary-challan-book-entry`
- `light/tds.return-imported-done`
- `light/tds.return-imported`
- `light/wide.balance-sheet.default`
- `light/wide.home.default`
- `light/wide.sales-invoice.default`

