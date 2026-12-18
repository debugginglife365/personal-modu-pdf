// 화면 시험 도구: 정적 서버(ui/), Playwright(Chromium), 가짜 엔진 주입, 쪽 그림 흉내
const http = require('http'), fs = require('fs'), path = require('path');
const { chromium } = require('playwright');
const ROOT = path.resolve(__dirname, '../../ui');
const CONF = JSON.parse(fs.readFileSync(path.resolve(__dirname, '../../src-tauri/tauri.conf.json'), 'utf8'));
const CSP = CONF.app.security.csp;
const MIME = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8' };
const FAKE = fs.readFileSync(path.join(__dirname, 'fake-engine.js'), 'utf8');

function serve() {
  return new Promise(res => {
    const s = http.createServer((req, rsp) => {
      let p = decodeURIComponent(req.url.split('?')[0]); if (p === '/') p = '/index.html';
      const f = path.join(ROOT, p);
      if (!f.startsWith(ROOT) || !fs.existsSync(f)) { rsp.writeHead(404); rsp.end('not found'); return; }
      rsp.writeHead(200, { 'Content-Type': MIME[path.extname(f)] || 'application/octet-stream', 'Content-Security-Policy': CSP, 'Cache-Control': 'no-store' });
      rsp.end(fs.readFileSync(f));
    }).listen(0, '127.0.0.1', () => res({ server: s, url: `http://127.0.0.1:${s.address().port}/` }));
  });
}
const svg = (w, h, label) => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"><rect width="100%" height="100%" fill="#fff"/><rect x="${w * .1}" y="${h * .1}" width="${w * .8}" height="${h * .03}" fill="#444"/><rect x="${w * .1}" y="${h * .2}" width="${w * .5}" height="${h * .03}" fill="#888"/><text x="${w / 2}" y="${h * .6}" font-size="${w / 8}" text-anchor="middle" fill="#bbb">${label}</text></svg>`;

async function launch() {
  const exe = process.env.PLAYWRIGHT_CHROMIUM || path.join(process.env.HOME, '.cache/ms-playwright/chromium-1248/chrome-linux64/chrome');
  return chromium.launch({ executablePath: exe, args: ['--no-sandbox'] });
}
/** 새 화면을 연다. opts: viewport, theme, setup(fake) */
async function newApp(browser, url, opts = {}) {
  const ctx = await browser.newContext({ viewport: opts.viewport || { width: 1280, height: 800 }, userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/120 ModuTest', colorScheme: opts.dark ? 'dark' : 'light', deviceScaleFactor: 1 });
  const page = await ctx.newPage();
  const errors = [], reqs = [];
  page.on('pageerror', e => errors.push('pageerror: ' + e.message));
  page.on('console', m => { if (m.type() === 'error') errors.push('console: ' + m.text()); });
  page.on('requestfailed', r => { if (!r.url().includes('modupdf.localhost')) errors.push('requestfailed: ' + r.url()); });
  await ctx.route('http://modupdf.localhost/**', route => {
    const u = new URL(route.request().url()); reqs.push(u.pathname + u.search);
    const m = u.pathname.match(/^\/(page|thumb)\/(\d+)\/(\d+)/);
    if (m) { const w = +(u.searchParams.get('w') || 160); route.fulfill({ status: 200, contentType: 'image/svg+xml', body: svg(w, Math.round(w * 842 / 595), '쪽 ' + m[3]) }); }
    else route.fulfill({ status: 200, contentType: 'image/svg+xml', body: svg(300, 120, '서명') });
  });
  if (opts.setup) await page.addInitScript(opts.setup);
  await page.addInitScript(FAKE);
  if (opts.init) await page.addInitScript(opts.init);
  await page.goto(url);
  await page.waitForSelector('body[data-ready="1"]');
  return { page, ctx, errors, reqs, calls: () => page.evaluate(() => window.__fake.calls), fake: fn => page.evaluate(fn) };
}
const sleep = ms => new Promise(r => setTimeout(r, ms));
/** 파일 열기 버튼으로 가짜 경로를 연다 */
async function openDoc(app, p = '/t/계약서.pdf') {
  const { page } = app;
  await page.evaluate(x => { window.__fake.pickOpen = [x]; }, p);
  await page.click('#title [data-act="openFile"]');
  await page.waitForSelector('.tab.on');
  await sleep(150);
}
const calls = async (app, cmd) => (await app.calls()).filter(c => c.cmd === cmd);
module.exports = { serve, launch, newApp, openDoc, sleep, calls, svg };
