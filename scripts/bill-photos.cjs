// Draws the SVG pages of `bill_ocr draw` as PNG pictures at 300 dots to the inch.
// Usage: node scripts/bill-photos.cjs <pages> [font]
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
(async () => {
  const dir = path.resolve(process.argv[2]);
  const browser = await chromium.launch();
  const page = await browser.newPage({
    viewport: { width: 595, height: 842 },
    deviceScaleFactor: 300 / 72,
  });
  for (const f of fs.readdirSync(dir).filter((f) => f.endsWith('.svg'))) {
    let svg = fs.readFileSync(path.join(dir, f), 'utf8');
    if (process.argv[3]) svg = svg.replaceAll('Liberation Sans', process.argv[3]);
    await page.setContent(`<style>body{margin:0}svg{display:block}</style>${svg}`);
    await page.screenshot({ path: path.join(dir, f.replace('.svg', '.png')) });
  }
  await browser.close();
})();
