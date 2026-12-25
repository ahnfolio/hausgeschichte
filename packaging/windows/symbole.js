// Erzeugt aus packaging/macos/symbol.svg die Symbole für Windows (hausgeschichte.ico) und Linux
// (hausgeschichte.png), ohne den Rand, den macOS um das Symbol lässt. Braucht Node mit Playwright
// und Python 3:  node packaging/windows/symbole.js
const { chromium } = require('playwright');
const { execFileSync } = require('child_process');
const fs = require('fs'), os = require('os'), path = require('path');
(async () => {
  const wurzel = path.join(__dirname, '..');
  const svg = fs.readFileSync(path.join(wurzel, 'macos/symbol.svg'), 'utf8')
    // Das Quadrat liegt zwischen 100 und 924.
    .replace(/width="1024" height="1024" viewBox="[^"]*"/, 'width="100%" height="100%" viewBox="97 97 830 830"');
  const arbeit = fs.mkdtempSync(path.join(os.tmpdir(), 'symbole-'));
  const browser = await chromium.launch();
  const bilder = [];
  for (const g of [16, 20, 24, 32, 40, 48, 64, 128, 256]) {
    const seite = await browser.newPage({ viewport: { width: g, height: g } });
    await seite.setContent(`<style>body{margin:0}svg{display:block}</style>${svg}`);
    bilder.push(path.join(arbeit, `${g}.png`));
    await seite.screenshot({ path: bilder.at(-1), omitBackground: true });
  }
  await browser.close();
  execFileSync('python3', [path.join(__dirname, 'ico.py'), path.join(__dirname, 'hausgeschichte.ico'), ...bilder]);
  fs.copyFileSync(bilder.at(-1), path.join(wurzel, 'linux/hausgeschichte.png'));
  fs.rmSync(arbeit, { recursive: true });
})();
