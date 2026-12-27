// Puts the clips, texts and maps together, one JPEG per frame, see README.md.
//   node tools/promo/compose.js [--clips=FOLDER] [--out=FOLDER] [FROM:TO[:STEP]]...
const fs = require('fs'), http = require('http'), path = require('path'), zlib = require('zlib');
const { chromium } = (() => { try { return require('playwright-core'); } catch { return require('playwright'); } })();
const repo = path.resolve(__dirname, '../..'), option = (k, or) => (process.argv.find(a => a.startsWith(`--${k}=`)) || `=${or}`).split('=').slice(1).join('=');
const clips = path.resolve(option('clips', path.join(repo, 'target/promo/clips'))), out = path.resolve(option('out', path.join(repo, 'target/promo/frames')));
const parts = process.argv.slice(2).filter(a => !a.startsWith('--')).map(a => a.split(':').map(Number));

function list() {
  const all = {};
  for (const name of fs.existsSync(clips) ? fs.readdirSync(clips) : []) {
    const at = path.join(clips, name), frames = fs.readdirSync(at).filter(f => /^c\d+\.png$/.test(f)).length, csv = path.join(at, 'c.csv');
    all[name] = { frames, csv: fs.existsSync(csv) ? fs.readFileSync(csv, 'utf8').trim().split('\n').map(l => l.split(',').map(Number)) : null };
  }
  return JSON.stringify(all);
}
const types = { '.svg': 'image/svg+xml', '.html': 'text/html', '.js': 'text/javascript', '.json': 'application/json', '.png': 'image/png' };
function serve(q, r) {
  const url = decodeURIComponent(q.url.split('?')[0]);
  r.setHeader('content-type', types[path.extname(url)] || 'application/octet-stream');
  try {
    if (url === '/clips.json') return r.end(list());
    const file = url.startsWith('/clips/') ? path.join(clips, url.slice(7)) : path.join(repo, url);
    r.end(fs.existsSync(file + '.gz') ? zlib.gunzipSync(fs.readFileSync(file + '.gz')) : fs.readFileSync(file));
  } catch { r.statusCode = 404; r.end(); }
}
(async () => {
  fs.mkdirSync(out, { recursive: true });
  const server = http.createServer(serve).listen(0, '127.0.0.1'); await new Promise(ok => server.once('listening', ok));
  let browser;   // its own, or the one that Windows has
  for (const channel of [undefined, 'msedge', 'chrome']) { try { browser = await chromium.launch({ channel }); break; } catch (e) { if (channel === 'chrome') throw e; } }
  const page = await browser.newPage(); let bad = 0;
  page.on('pageerror', e => { bad++; console.error(e.message); });
  await page.goto(`http://127.0.0.1:${server.address().port}/tools/promo/video.html`); await page.evaluate(() => setup());
  const total = await page.evaluate(() => T.end);
  for (const [a, b, step] of parts.length ? parts : [[0, total]]) for (let n = a; n < Math.min(b || a + 1, total); n += step || 1) {
    const url = await page.evaluate(async n => { await draw(n); return document.getElementById('c').toDataURL('image/jpeg', .95); }, n);
    fs.writeFileSync(path.join(out, `${String(n).padStart(4, '0')}.jpg`), Buffer.from(url.split(',')[1], 'base64'));
  }
  await browser.close(); server.close(); console.log(`${total} frames in all`); process.exitCode = bad ? 1 : 0;
})();
