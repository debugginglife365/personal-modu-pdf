const assert = require('assert');
const { openDoc, sleep, calls } = require('./harness.cjs');
const T = [];
const test = (name, fn) => T.push({ name, fn });
const run = async (ctx, opts, body) => { const app = await ctx.newApp(ctx.browser, ctx.url, opts); try { await body(app); assert.deepStrictEqual(app.errors, [], '콘솔 오류: ' + app.errors.join(' | ')); } finally { await app.ctx.close(); } };

test('00 시작 화면과 파일 열기', async c => run(c, {}, async app => {
  const { page } = app;
  assert.ok(await page.isVisible('.home .dz'));
  assert.match(await page.textContent('#priv'), /내 PC에서만 처리/);
  await openDoc(app);
  assert.ok(await page.isVisible('.pages'));
  assert.strictEqual(await page.locator('.tab').count(), 1);
}));

test('00 실행 파일을 설정보다 먼저 열고 준비 중을 표시', async c => run(c, { init: () => {
  const invoke = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = async (cmd, args) => {
    if (cmd === 'take_launch_paths') return ['/t/start.pdf'];
    if (cmd === 'settings_get') { await new Promise(r => setTimeout(r, 800)); window.__settingsReady = true; }
    if (cmd === 'open_documents') { window.__openedBeforeSettings = !window.__settingsReady; await new Promise(r => setTimeout(r, 150)); }
    return invoke(cmd, args);
  };
  new MutationObserver(() => { if (document.querySelector('#stage [role=status]')) window.__sawLoading = true; }).observe(document, { childList: true, subtree: true });
} }, async app => {
  assert.strictEqual(await app.page.evaluate(() => window.__openedBeforeSettings), true);
  assert.strictEqual(await app.page.evaluate(() => window.__sawLoading), true);
  assert.ok(await app.page.isVisible('.pages'));
}));

test('00 편집 중 새 파일을 열면 준비 상태 뒤 보기로 전환', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('F7');
  await page.evaluate(() => {
    const invoke = window.__TAURI__.core.invoke;
    window.__TAURI__.core.invoke = async (cmd, args) => { if (cmd === 'open_documents') await new Promise(r => setTimeout(r, 300)); return invoke(cmd, args); };
    window.__modupdf.openPaths(['/t/new.pdf']);
  });
  assert.match(await page.locator('#stage').innerText(), /파일을 준비/);
  await page.waitForSelector('.pages');
  assert.strictEqual(await page.evaluate(() => window.__modupdf.S.mode), 'viewer');
  assert.match(await page.locator('.tab.on').innerText(), /new.pdf/);
}));

const key = (page, code, key) => page.evaluate(([c, k]) => window.dispatchEvent(new KeyboardEvent('keydown', { code: c, key: k, bubbles: true, cancelable: true })), [code, key]);
const box = (page, sel) => page.locator(sel).first().boundingBox();
const cnt = (app, cmd) => calls(app, cmd).then(a => a.length);
const mode = page => page.evaluate(() => window.__modupdf.S.mode);
const docState = page => page.evaluate(() => window.__modupdf.S.docs.map(d => ({ id: d.id, vis: d.st.pages.filter(p => !p.deleted).length, dirty: d.st.dirty, force: d.forceDirty })));
async function openMany(app, names) { for (const n of names) await openDoc(app, '/t/' + n); }
/** 가리기 모드에서 쪽 위를 끌어 가림상자를 만든다. 비율 좌표 */
async function drawMask(page, idx, fx, fy, fw, fh) {
  const b = await page.locator('.pbox[data-on]').nth(idx).boundingBox();
  await page.mouse.move(b.x + b.width * fx, b.y + b.height * fy); await page.mouse.down();
  await page.mouse.move(b.x + b.width * (fx + fw / 2), b.y + b.height * (fy + fh / 2), { steps: 4 });
  await page.mouse.move(b.x + b.width * (fx + fw), b.y + b.height * (fy + fh), { steps: 4 }); await page.mouse.up(); await sleep(250);
}
const toastText = page => page.locator('#toasts').innerText();

test('01 합친 문서는 저장하기 전까지 저장 안 됨 표시', async c => run(c, {}, async app => {
  const { page } = app; await openMany(app, ['a.pdf', 'b.pdf']);
  await page.click('#tool [data-act="dlgMerge"]'); await page.waitForSelector('#modal .dlg');
  await page.fill('#nm', '합침.pdf'); await page.click('#db1'); await page.waitForSelector('.tab.on .dot');
  assert.strictEqual(await page.locator('.tab').count(), 3);
  assert.match(await page.textContent('.tab.on'), /합침/);
  await page.keyboard.press('Control+s'); await page.waitForSelector('#nm'); await page.keyboard.press('Enter'); await page.waitForSelector('#verify, #modal .dlg');
  await sleep(200); await page.keyboard.press('Escape');
  assert.strictEqual(await page.locator('.tab.on .dot').count(), 0, '저장 뒤 점이 없어야 함');
}));

test('02 되돌리기 토스트는 그 작업·그 문서에만 유효', async c => run(c, {}, async app => {
  const { page } = app; await openMany(app, ['a.pdf', 'b.pdf']);
  await page.keyboard.press('F6'); await sleep(200);
  await page.click('.card >> nth=0'); await page.keyboard.press('Delete'); await sleep(200);
  assert.match(await toastText(page), /1쪽을 삭제/); assert.strictEqual(await page.locator('#toasts .toast button').count(), 1);
  await page.click('.card >> nth=0'); await page.keyboard.press('Delete'); await sleep(200);
  assert.strictEqual(await page.locator('#toasts .toast button').count(), 1, '앞 작업의 되돌리기는 사라져야 함');
  await page.click('.tab >> nth=0'); await sleep(200);
  assert.strictEqual(await page.locator('#toasts .toast button').count(), 0, '다른 문서로 가면 닫힘');
}));

test('03 서명·날짜는 보이는 영역 가운데에 들어감', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('F9'); await sleep(300);
  await page.evaluate(() => { const st = document.querySelector('#stage'); const b = document.querySelectorAll('.pbox')[1]; st.scrollTop = b.offsetTop - 200; }); await sleep(300);
  await page.click('#insp [data-act=addMark][data-arg=date]'); await sleep(300); await page.keyboard.press('Enter'); await sleep(400);
  const r = await page.evaluate(() => {
    const d = window.__modupdf.S.docs[0], idx = d.st.pages.findIndex(p => p.overlays.length), o = document.querySelectorAll('.pbox')[idx].querySelector('.obj').getBoundingClientRect(), st = document.querySelector('#stage').getBoundingClientRect(), pb = document.querySelectorAll('.pbox')[idx].getBoundingClientRect();
    const t = Math.max(st.top, pb.top), b = Math.min(st.bottom, pb.bottom);
    return { idx, oc: (o.top + o.bottom) / 2, vc: (t + b) / 2 };
  });
  assert.ok(Math.abs(r.oc - r.vc) < 12, `가운데에서 벗어남 ${r.oc} vs ${r.vc}`);
}));

test('04 모드 전환 시 너비 맞춤은 패널 폭을 빼고 계산', async c => run(c, { viewport: { width: 1024, height: 700 } }, async app => {
  const { page } = app; await openDoc(app);
  for (const k of ['F7', 'F8', 'F6', 'F5', 'F7']) {
    await page.keyboard.press(k); await sleep(350);
    if (k === 'F6') continue;
    const r = await page.evaluate(() => { const st = document.querySelector('#stage'), b = document.querySelector('.pbox').getBoundingClientRect(), s = st.getBoundingClientRect(); return { sw: st.scrollWidth, cw: st.clientWidth, l: b.left - s.left, r: s.right - b.right }; });
    assert.ok(r.sw <= r.cw + 1, `${k}: 가로 스크롤이 생김 ${r.sw}>${r.cw}`);
    assert.ok(r.l >= 0 && r.r >= 0, `${k}: 쪽이 패널 밑으로 들어감`);
  }
}));

test('05 개체를 선택하고 Delete 하면 그 개체가 지워짐(쪽은 안 지워짐)', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('F7'); await sleep(300);
  await drawMask(page, 0, .2, .5, .3, .05);
  assert.strictEqual(await page.locator('.pbox[data-on] .obj.mask').count(), 1);
  await page.click('.obj.mask'); await sleep(100); await page.keyboard.press('Delete'); await sleep(300);
  assert.strictEqual(await page.locator('.pbox .obj.mask').count(), 0);
  assert.strictEqual(await cnt(app, 'overlay_remove'), 1); assert.strictEqual(await cnt(app, 'pages_set_deleted'), 0);
}));

test('06 후보가 남은 채 저장하면 가리고 저장(이미지화)이 기본', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('F7'); await sleep(300); await page.click('[data-act=autoFind]'); await sleep(400);
  await page.keyboard.press('Control+s'); await page.waitForSelector('#nm');
  assert.match(await page.textContent('#pendnote'), /3곳/);
  assert.match(await page.textContent('#db2'), /가리고 저장/); assert.ok(await page.locator('#db2.pri').count());
  await page.keyboard.press('Enter'); await page.waitForSelector('#verify'); await sleep(100);
  assert.strictEqual(await cnt(app, 'mask_apply'), 1); assert.strictEqual(await cnt(app, 'save_document'), 1);
  assert.match(await page.textContent('#verify'), /검증 통과/);
}));

test('07 개인정보 자동 찾기를 반복해도 가림이 겹쳐 쌓이지 않음', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('F7'); await sleep(300);
  await page.click('[data-act=autoFind]'); await sleep(300); await page.click('[data-act=candApply]'); await sleep(400);
  const n1 = await page.evaluate(() => window.__modupdf.S.docs[0].st.pages.reduce((a, p) => a + p.overlays.length, 0));
  assert.strictEqual(n1, 3);
  await page.click('[data-act=autoFind]'); await sleep(400);
  assert.match(await toastText(page), /새로 가릴 곳이 없습니다/);
  assert.strictEqual(await page.locator('[data-act=candApply]').count(), 0);
  assert.strictEqual(await page.evaluate(() => window.__modupdf.S.docs[0].st.pages.reduce((a, p) => a + p.overlays.length, 0)), 3);
}));

test('08 슬라이더를 쓴 뒤에도 Delete와 단축키가 동작', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('F6'); await sleep(250);
  await page.click('.card >> nth=0'); await page.focus('#tsize'); await page.keyboard.press('ArrowRight'); await sleep(150);
  await page.keyboard.press('Delete'); await sleep(300);
  assert.strictEqual(await cnt(app, 'pages_set_deleted'), 1);
  assert.strictEqual(await page.locator('.card').count(), 2);
  await page.focus('#tsize'); await page.keyboard.press('Control+z'); await sleep(300);
  assert.strictEqual(await page.locator('.card').count(), 3, '슬라이더 뒤 Ctrl+Z');
}));

test('09 긴 글자는 줄이 바뀌고 더블클릭으로 고침', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.click('#tool [data-act=tools]'); await page.click('[data-arg="주석·글자 넣기"]'); await page.waitForSelector('#nt');
  await page.fill('#nt', '이것은 아주 긴 문장입니다 '.repeat(8)); await page.keyboard.press('Enter'); await sleep(300);
  assert.ok(await page.locator('#placehint').count() === 1, '놓을 곳을 고르라는 안내가 보여야 함');
  await page.keyboard.press('Enter'); await sleep(500);   // Enter = 보이는 가운데에 바로 넣기
  const r = await page.evaluate(() => { const o = window.__modupdf.S.docs[0].st.pages[0].overlays[0]; return o.rect.h; });
  assert.ok(r > 0.04, `여러 줄 높이여야 함 ${r}`);
  const b = await box(page, '.obj'); await page.mouse.dblclick(b.x + b.width / 2, b.y + b.height / 2); await page.waitForSelector('#et');
  await page.fill('#et', '고친 글자'); await page.keyboard.press('Enter'); await sleep(400);
  const t = (await calls(app, 'overlay_update')).at(-1); assert.strictEqual(t.args.overlay.text, '고친 글자');
}));

test('10 형광펜은 가로·세로를 따로 조절', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.click('#tool [data-act=tools]'); await page.click('[data-arg="주석·글자 넣기"]'); await page.selectOption('#nk', 'hl'); await page.click('#db1'); await sleep(300); await page.keyboard.press('Enter'); await sleep(500);
  const get = () => page.evaluate(() => window.__modupdf.S.docs[0].st.pages[0].overlays[0].rect);
  const r0 = await get(); const eh = await box(page, '.obj.sel .h[data-h="e"]');
  await page.mouse.move(eh.x + 3, eh.y + 3); await page.mouse.down(); await page.mouse.move(eh.x + 83, eh.y + 3, { steps: 5 }); await page.mouse.up(); await sleep(400);
  const r1 = await get(); assert.ok(r1.w > r0.w + .03 && Math.abs(r1.h - r0.h) < .002, `가로만: ${JSON.stringify([r0, r1])}`);
  const sh = await box(page, '.obj.sel .h[data-h="s"]');
  await page.mouse.move(sh.x + 3, sh.y + 3); await page.mouse.down(); await page.mouse.move(sh.x + 3, sh.y + 33, { steps: 5 }); await page.mouse.up(); await sleep(400);
  const r2 = await get(); assert.ok(r2.h > r1.h + .01 && Math.abs(r2.w - r1.w) < .002, `세로만: ${JSON.stringify([r1, r2])}`);
}));

test('11 대화상자·입력칸 안에서는 단축키가 새지 않음', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  await page.keyboard.press('F6'); await sleep(200); await page.click('.card >> nth=0'); await page.keyboard.press('Control+s'); await page.waitForSelector('#nm');
  for (const k of ['F7', 'F8', 'Delete', 'KeyR', 'F6']) await page.keyboard.press(k === 'KeyR' ? 'r' : k);
  assert.strictEqual(await mode(page), 'organize'); assert.strictEqual(await cnt(app, 'pages_set_deleted') + await cnt(app, 'pages_rotate'), 0);
  await page.keyboard.press('Escape'); await page.keyboard.press('F5'); await sleep(200); await page.keyboard.press('Control+f'); await page.waitForSelector('#q');
  await page.keyboard.type('rh'); await page.keyboard.press('Delete'); await page.keyboard.press('Backspace');
  assert.strictEqual(await cnt(app, 'pages_rotate'), 0); assert.strictEqual(await cnt(app, 'pages_set_deleted'), 0);
}));

test('12 뷰어에서는 Delete로 쪽이 지워지지 않음', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('Delete'); await page.keyboard.press('Backspace'); await sleep(200);
  assert.strictEqual(await cnt(app, 'pages_set_deleted'), 0); assert.strictEqual((await docState(page))[0].vis, 3);
}));

test('13 150쪽 문서는 보이는 쪽만 그림을 요청(가상 스크롤)', async c => run(c, {}, async app => {
  const { page, reqs } = app; await openDoc(app, '/t/big.pdf'); await sleep(600);
  const pages = new Set(reqs.filter(r => r.startsWith('/page/')).map(r => r.split('/')[3].split('?')[0]));
  assert.ok(pages.size <= 8, `처음 요청한 쪽이 너무 많음: ${pages.size}`);
  await page.evaluate(() => { document.querySelector('#stage').scrollTop = 1e9; }); await sleep(800);
  const last = await page.evaluate(() => [...window.__modupdf.S.docs[0].st.pages].at(-1).id);
  assert.ok(reqs.some(r => r.startsWith(`/page/1/${last}?`)), '끝 쪽 그림을 요청해야 함');
  assert.ok(await page.locator('.pbox[data-on]').count() <= 8);
}));

test('14 페이지 정리에서 끌어서 순서 변경(포인터)', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('F6'); await sleep(250);
  const a = await box(page, '.card >> nth=0'), z = await box(page, '.card >> nth=2');
  await page.mouse.move(a.x + 30, a.y + 40); await page.mouse.down(); await page.mouse.move(a.x + 60, a.y + 50, { steps: 3 }); await page.mouse.move(z.x + z.width - 5, z.y + 60, { steps: 6 }); await page.mouse.up(); await sleep(400);
  const m = await calls(app, 'pages_move'); assert.strictEqual(m.length, 1); assert.strictEqual(m[0].args.beforePageId, null);
}));

test('35 보기 화면 썸네일을 끌어 순서 변경, 끌기 뒤 클릭 이동은 막힘', async c => run(c, { viewport: { width: 1024, height: 700 } }, async app => {
  const { page } = app; await openDoc(app);
  await page.waitForSelector('.sthumb'); await sleep(200);
  const a = await box(page, '.sthumb >> nth=0'), z = await box(page, '.sthumb >> nth=2');
  const curBefore = await page.evaluate(() => document.querySelector('.sthumb.cur')?.dataset.idx);
  await page.mouse.move(a.x + a.width / 2, a.y + 40); await page.mouse.down(); await page.mouse.move(a.x + a.width / 2, a.y + 60, { steps: 3 });
  await page.mouse.move(z.x + z.width / 2, z.y + z.height - 4, { steps: 6 });
  assert.ok(await page.locator('.insline').count() === 1, '놓을 위치 표시선이 보여야 함');
  await page.mouse.up(); await sleep(400);
  const m = await calls(app, 'pages_move'); assert.strictEqual(m.length, 1); assert.strictEqual(m[0].args.beforePageId, null);   // 맨 끝으로
  assert.ok(await page.locator('.insline').count() === 0 && await page.locator('.ghost-drag').count() === 0, '끌기 표시가 정리돼야 함');
  // 짧게 누르기만 하면 기존처럼 그 쪽으로 이동하고 순서는 그대로
  const before = (await calls(app, 'pages_move')).length;
  await page.click('.sthumb >> nth=1'); await sleep(200);
  assert.strictEqual((await calls(app, 'pages_move')).length, before);
  void curBefore;
}));

test('36 글자·날짜는 클릭한 곳에 놓이고 Esc로 취소', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('F9'); await sleep(300);
  await page.click('#insp [data-act=addMark][data-arg=date]'); await sleep(250);
  assert.ok(await page.locator('#placehint').count() === 1 && await page.evaluate(() => document.body.classList.contains('placing')), '배치 모드 안내');
  await page.keyboard.press('Escape'); await sleep(150);
  assert.ok(await page.locator('#placehint').count() === 0, 'Esc로 취소');
  assert.strictEqual((await calls(app, 'overlay_add')).length, 0, '취소하면 아무것도 넣지 않음');
  await page.click('#insp [data-act=addMark][data-arg=date]'); await sleep(250);
  const pb = await box(page, '.pbox >> nth=0'), tx = pb.x + pb.width * .25, ty = pb.y + Math.min(pb.height * .7, 300);   // 화면 안에 보이는 곳
  await page.mouse.click(tx, ty); await sleep(500);
  const o = await box(page, '.obj'); const cx = o.x + o.width / 2, cy = o.y + o.height / 2;
  assert.ok(Math.abs(cx - tx) < 12 && Math.abs(cy - ty) < 12, `클릭한 곳 가운데에 놓여야 함 (${Math.round(cx - tx)}, ${Math.round(cy - ty)})`);
  assert.ok(await page.locator('#placehint').count() === 0, '놓은 뒤 안내가 사라짐');
  assert.strictEqual((await calls(app, 'overlay_add')).length, 1);
}));

test('15 보관함 서명을 쪽 위로 끌어다 놓기', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.evaluate(() => { window.__fake.vault = [{ id: 'v1', name: '홍길동 서명', kind: 'signature', createdAt: 1, wPx: 300, hPx: 120 }]; });
  await page.keyboard.press('F8'); await sleep(500);
  const v = await box(page, '[data-vault="v1"]'), p = await box(page, '.pbox[data-on]');
  const tx = p.x + p.width * .5, ty = p.y + p.height * .3;
  await page.mouse.move(v.x + 20, v.y + 20); await page.mouse.down(); await page.mouse.move(v.x - 60, v.y + 30, { steps: 4 }); await page.mouse.move(tx, ty, { steps: 8 }); await page.mouse.up(); await sleep(500);
  const o = (await calls(app, 'overlay_add')).at(-1).args.overlay; assert.strictEqual(o.type, 'image');
  const cx = o.rect.x + o.rect.w / 2, cy = o.rect.y + o.rect.h / 2; assert.ok(Math.abs(cx - .5) < .03 && Math.abs(cy - .3) < .03, `놓은 자리 ${cx},${cy}`);
}));

test('16 탐색기 파일 끌어놓기: 썸네일 위=이 위치에 합치기, 그 밖=새 탭', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  const t1 = await box(page, '#sidelist [data-idx="1"]');
  await page.evaluate(([x, y]) => { window.__fake.emit('drag-hover', { over: true }); window.__fake.emit('drag-over', { x, y }); }, [t1.x + 40, t1.y + 10]); await sleep(100);
  assert.ok(await page.isVisible('.insline')); assert.match(await page.textContent('#fd-label'), /쪽 자리에 합칩니다/);
  await page.evaluate(([x, y]) => window.__fake.emit('files-dropped', { paths: ['/t/x.pdf'], x, y }), [t1.x + 40, t1.y + 10]); await sleep(500);
  assert.strictEqual(await cnt(app, 'pages_insert_files'), 1); assert.strictEqual(await page.locator('.tab').count(), 1);
  await page.evaluate(() => window.__fake.emit('files-dropped', { paths: ['/t/y.pdf'], x: 600, y: 30 })); await sleep(500);
  assert.strictEqual(await page.locator('.tab').count(), 2);
}));

test('17 한글 입력 상태에서도 글자 단축키 동작(event.code)', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  await key(page, 'KeyR', 'ㄱ'); await sleep(300); assert.strictEqual(await cnt(app, 'pages_rotate'), 1);
  await key(page, 'KeyH', 'ㅗ'); await sleep(100); assert.ok(await page.locator('[data-act=toolHand].on').count());
}));

test('18 업데이트: 시작 때 확인만, 누르기 전엔 내려받지 않고 저장 안 된 문서가 있으면 재시작 막음', async c => run(c, { init: () => { window.__fake.settings.checkUpdatesOnStart = true; window.__fake.update = { available: true, currentVersion: '1.0.0', version: '1.1.0', notes: '고침' }; } }, async app => {
  const { page } = app; await page.waitForSelector('#upbtn', { timeout: 4000 });
  assert.match(await page.textContent('#upbtn'), /업데이트/); assert.strictEqual(await cnt(app, 'update_download'), 0);
  await openDoc(app); await page.keyboard.press('F6'); await sleep(200); await page.click('.card >> nth=0'); await page.keyboard.press('Delete'); await sleep(300);
  await page.click('#upbtn'); await page.click('[data-act=upNow]'); await page.waitForFunction(() => document.querySelector('#upbtn')?.textContent.includes('설치'), null, { timeout: 4000 });
  assert.strictEqual(await cnt(app, 'update_download'), 1); assert.strictEqual(await cnt(app, 'update_install'), 0);
  if (!(await page.isVisible('#update'))) await page.click('#upbtn'); await page.click('[data-act=upRestart]'); await page.waitForSelector('#modal .dlg');
  assert.match(await page.textContent('#modal'), /저장하기 전에는 다시 시작하지 않습니다/); assert.strictEqual(await cnt(app, 'update_install'), 0);
  await page.keyboard.press('Escape');
}));

test('19 업데이트: 저장소가 정해지지 않으면 오류 없이 사용할 수 없음 표시', async c => run(c, { init: () => { window.__fake.repoSet = false; window.__fake.settings.checkUpdatesOnStart = true; } }, async app => {
  const { page } = app; await sleep(1800);
  assert.strictEqual(await page.locator('#upbtn').count(), 0); assert.ok(!(await toastText(page)).includes('오류'));
  await page.click('#title [data-act=settings]'); await page.click('#chk'); await page.waitForFunction(() => document.querySelector('#chkres')?.textContent.includes('사용할 수 없음'));
}));

test('20 외부 OCR: 기본 꺼짐, 켜면 상태 표시, 실행마다 경고·먼저 마스킹·확인', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app, '/t/scan.pdf');
  assert.match(await page.textContent('#priv'), /내 PC에서만 처리/);
  await page.click('#tool [data-act=ocr]'); await page.waitForSelector('#modal .dlg');
  assert.ok(await page.locator('[name=eng][value=claude]').isDisabled(), '외부 엔진은 꺼진 상태에서 고를 수 없음');
  await page.click('#ex'); await page.waitForSelector('#modal .dlg'); assert.match(await page.textContent('#priv'), /외부 OCR 켜짐/);
  await page.check('[name=eng][value=claude]'); await page.fill('#key', 'sk-test'); await page.click('#db1'); await page.waitForSelector('#extwarn');
  const w = await page.textContent('#extwarn'); assert.match(w, /요금/); assert.match(w, /유출/); assert.ok(await page.locator('#modal >> text=먼저 마스킹').count());
  assert.strictEqual(await cnt(app, 'ocr_run'), 0, '확인 전에는 실행하지 않음');
  await page.click('#modal >> text=보내고 실행'); await page.waitForSelector('#modal >> text=글자 인식 완료'); const run1 = (await calls(app, 'ocr_run'))[0]; assert.strictEqual(run1.args.confirmed, true);
  await page.keyboard.press('Escape');
}));

test('21 title 속성을 쓰지 않음(맞춤 툴팁)과 다크 모드 색은 변수로', async c => run(c, { dark: true }, async app => {
  const { page } = app; await openDoc(app);
  for (const k of ['F5', 'F6', 'F7', 'F8']) { await page.keyboard.press(k); await sleep(250); assert.strictEqual(await page.locator('[title]').count(), 0, k + ' 화면에 title 있음'); }
  await page.click('[data-act=tools]'); assert.strictEqual(await page.locator('[title]').count(), 0);
  await page.hover('[data-act=toolsBack], #status button >> nth=0'); 
  assert.strictEqual(await page.evaluate(() => document.documentElement.dataset.theme), 'dark');
}));

test('22 대화상자 포커스가 안에 갇힘', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('Control+s'); await page.waitForSelector('#nm');
  for (let i = 0; i < 9; i++) { await page.keyboard.press('Tab'); assert.ok(await page.evaluate(() => !!document.activeElement.closest('#modal')), 'Tab ' + i); }
  for (let i = 0; i < 9; i++) { await page.keyboard.press('Shift+Tab'); assert.ok(await page.evaluate(() => !!document.activeElement.closest('#modal'))); }
}));

test('23 확대하면 해상도를 다시 요청', async c => run(c, {}, async app => {
  const { page, reqs } = app; await openDoc(app); await sleep(300);
  const w0 = Math.max(...reqs.filter(r => r.startsWith('/page/')).map(r => +new URL('http://x' + r).searchParams.get('w')));
  for (let i = 0; i < 4; i++) await page.click('[data-act=zoomIn]'); await sleep(900);
  const w1 = Math.max(...reqs.filter(r => r.startsWith('/page/')).map(r => +new URL('http://x' + r).searchParams.get('w')));
  assert.ok(w1 > w0, `${w0} -> ${w1}`);
}));

test('24 안 저장한 탭을 닫으면 확인창', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('F6'); await sleep(200); await page.click('.card >> nth=0'); await page.keyboard.press('Delete'); await sleep(300);
  await page.keyboard.press('Control+w'); await page.waitForSelector('#modal .dlg'); assert.match(await page.textContent('#modal'), /저장하지 않고 닫을까요/);
  await page.click('#modal >> text=저장 안 함'); await sleep(300); assert.strictEqual(await page.locator('.tab').count(), 0);
}));

test('25 암호 PDF는 암호를 물어 다시 연다', async c => run(c, {}, async app => {
  const { page } = app; await page.evaluate(() => { window.__fake.pickOpen = ['/t/pw.pdf']; }); await page.click('#title [data-act=openFile]'); await page.waitForSelector('#pw');
  await page.fill('#pw', '0000'); await page.keyboard.press('Enter'); await page.waitForFunction(() => document.querySelector('#modal .sub')?.textContent.includes('맞지 않습니다'));
  await page.fill('#pw', '1234'); await page.keyboard.press('Enter'); await page.waitForSelector('.tab.on');
}));

test('26 모든 도구 카드가 오류 없이 열림', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  const names = await (async () => { await page.click('#tool [data-act=tools]'); return page.$$eval('.tc', els => els.map(e => e.dataset.arg)); })();
  assert.ok(names.length >= 28, '도구 수 ' + names.length);
  for (const n of names) {
    if (!(await page.isVisible('.tools'))) await page.click('#tool [data-act=tools]');
    await page.click(`.tc[data-arg="${n}"]`); await sleep(350);
    if (await page.isVisible('#modal .dlg')) await page.keyboard.press('Escape');
    await page.evaluate(() => document.querySelectorAll('#toasts .toast').forEach(t => t.remove()));
  }
}));

test('27 서명 만들기: 그리기→보관함 저장, 이번만 넣기', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('F8'); await sleep(300);
  await page.click('[data-act=dlgSign]'); await page.waitForSelector('#pad');
  const pb = await box(page, '#pad'); await page.mouse.move(pb.x + 50, pb.y + 60); await page.mouse.down(); await page.mouse.move(pb.x + 200, pb.y + 120, { steps: 8 }); await page.mouse.move(pb.x + 120, pb.y + 40, { steps: 8 }); await page.mouse.up();
  await page.click('#db1'); await sleep(500);
  const adds = await calls(app, 'vault_add'); assert.strictEqual(adds.length, 1); assert.ok(adds[0].args.dataBase64.length > 100);
  assert.strictEqual(await page.locator('[data-vault^="v"]').count(), 1);
  await page.click('[data-act=dlgSign]'); await page.waitForSelector('#pad'); await page.click('#keep');
  const pb2 = await box(page, '#pad'); await page.mouse.move(pb2.x + 50, pb2.y + 60); await page.mouse.down(); await page.mouse.move(pb2.x + 200, pb2.y + 120, { steps: 8 }); await page.mouse.up();
  await page.click('#db1'); await sleep(600);
  assert.strictEqual((await calls(app, 'vault_add')).length, 1, '이번만 넣기는 보관함에 저장하지 않음');
  assert.strictEqual(await cnt(app, 'overlay_add'), 1);
  /* 보관함 삭제 + 되돌리기 */
  await page.hover('.cell >> nth=0'); await page.click('.cell .rm >> nth=0'); await sleep(300);
  assert.strictEqual(await cnt(app, 'vault_delete'), 1); assert.match(await toastText(page), /보관함에서/);
  await page.click('#toasts .toast button'); await sleep(300); assert.strictEqual(await cnt(app, 'vault_add'), 2);
}));

test('28 본문 검색: 결과 이동·스캔 안내', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.keyboard.press('Control+f'); await page.waitForSelector('#q');
  await page.keyboard.type('010-'); await sleep(600);
  assert.match(await page.textContent('#qn'), /1 \/ 2/); assert.ok(await page.locator('mark.hit').count() >= 1);
  await page.keyboard.press('Enter'); await sleep(300); assert.match(await page.textContent('#qn'), /2 \/ 2/);
  await page.keyboard.press('Escape'); assert.strictEqual(await page.locator('#find').count(), 0);
  await openDoc(app, '/t/scan.pdf'); await page.keyboard.press('Control+f'); await page.keyboard.type('계약'); await sleep(500);
  assert.match(await page.textContent('#qnote'), /스캔 그림 2쪽/);
}));

test('29 나누기: 범위 미리보기와 만들기', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.click('#tool [data-act=dlgSplit]'); await page.waitForSelector('#pv .out');
  await sleep(300); assert.ok(await page.locator('#pv .out').count() >= 2);
  await page.fill('#rg', '1-2'); await sleep(500); assert.strictEqual(await page.locator('#pv .out').count(), 1);
  await page.click('#db1'); await page.waitForSelector('#modal >> text=나누기 완료'); assert.strictEqual(await cnt(app, 'split_save'), 1);
}));

test('30 우클릭 메뉴와 손도구·전체 화면 종료', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); const b = await box(page, '.pbox[data-on]');
  await page.mouse.click(b.x + 100, b.y + 100, { button: 'right' }); await page.waitForSelector('#menu[style*="block"]'); assert.ok(await page.locator('#menu >> text=이 쪽 삭제').count());
  await page.keyboard.press('Escape'); assert.ok(!(await page.isVisible('#menu')));
  await page.keyboard.press('F11'); await sleep(300); assert.ok(await page.evaluate(() => document.body.classList.contains('fs'))); await page.keyboard.press('Escape'); await sleep(300);
  assert.ok(!(await page.evaluate(() => document.body.classList.contains('fs'))));
}));

test('31 웹뷰 기본 단축키(F5·Ctrl+P·Ctrl+W 등)는 앱 동작으로 바뀜', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  const prevented = await page.evaluate(() => ['F5', 'F12', 'F11'].map(k => { const e = new KeyboardEvent('keydown', { key: k, code: k, bubbles: true, cancelable: true }); window.dispatchEvent(e); return e.defaultPrevented; }));
  assert.deepStrictEqual(prevented, [true, true, true]);
  const p2 = await page.evaluate(() => ['KeyP', 'KeyU', 'KeyR', 'KeyN'].map(k => { const e = new KeyboardEvent('keydown', { key: k[3].toLowerCase(), code: k, ctrlKey: true, bubbles: true, cancelable: true }); window.dispatchEvent(e); return e.defaultPrevented; }));
  assert.deepStrictEqual(p2, [true, true, true, true]);
  await sleep(200); await page.keyboard.press('Escape');
}));

test('32 열기 실패: 이유·진단을 화면에 보여 주고 복사·환경 점검으로 이어짐', async c => run(c, {}, async app => {
  const { page } = app;
  await page.evaluate(() => window.__modupdf.openPaths(['/t/sealed-file.pdf']));
  await page.waitForSelector('#modal >> text=파일을 열지 못했습니다');
  const txt = await page.locator('#modal').innerText();
  assert.match(txt, /sealed-file\.pdf/); assert.match(txt, /문서 보안/); assert.match(txt, /FASOO/); assert.match(txt, /메모장/);
  assert.ok(await page.locator('#modal .diag').count() === 1);
  // 보안팀 요청 문구는 0.2.6에서 뺐다(버튼·안내 모두)
  assert.strictEqual(await page.locator('#modal button:has-text("보안팀")').count(), 0);
  assert.doesNotMatch(txt, /보안팀/);
  await page.click('#modal button:has-text("환경 점검")');
  await page.waitForSelector('#modal >> text=앱 실행 파일'); assert.strictEqual(await cnt(app, 'self_check'), 1);
  assert.match(await page.locator('#modal').innerText(), /통과/);
  await page.keyboard.press('Escape');
  await page.evaluate(() => window.__modupdf.openPaths(['/t/blocked.pdf']));
  await page.waitForSelector('#modal >> text=qpdf.exe'); assert.match(await page.locator('#modal').innerText(), /보안 프로그램/);
  await page.keyboard.press('Escape');
}));

test('33 설정의 환경 점검: 막힌 항목이 있으면 경고와 복사 버튼', async c => run(c, { init: () => { window.__fake.selfCheckBad = true; } }, async app => {
  const { page } = app;
  await page.evaluate(() => window.__modupdf.A.settings());
  await page.waitForSelector('#selfchk');
  assert.match(await page.locator('#modal').innerText(), /현재 버전 1\.0\.0 · 표준판/);
  assert.strictEqual(await page.locator('#modal button:has-text("보안팀")').count(), 0);
  await page.click('#selfchk');
  await page.waitForSelector('#modal >> text=막힌 항목이 1개');
  assert.match(await page.locator('#modal').innerText(), /복구 도구\(qpdf\) 실행/);
  assert.match(await page.locator('#modal').innerText(), /업데이트용 접속 확인에서 막힌 항목이 1개/);   // 네트워크 항목은 PDF 열기 경고와 따로 센다
  assert.ok(await page.locator('#modal button:has-text("결과 복사")').count() === 1);
  await page.keyboard.press('Escape');
}));

test('37 합치기·그림→PDF 창: 파일을 끌어다 놓으면 버튼 없이 바로 들어가고, 놓은 자리·Delete 빼기·걸러내기가 된다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  await page.evaluate(() => window.__modupdf.A.dlgMerge()); await page.waitForSelector('#ml [data-mi]');
  assert.strictEqual(await page.locator('#ml [data-mi]').count(), 1);
  assert.match(await page.locator('#modal').innerText(), /끌어다 놓으면 바로 추가/);
  const r = await box(page, '#ml');
  // 놓기 전: 목록 테두리와 끼워 넣을 자리가 보인다
  await page.evaluate(([x, y]) => { window.__fake.emit('drag-hover', { over: true }); window.__fake.emit('drag-over', { x, y }); }, [r.x + 40, r.y + r.h - 20]); await sleep(100);
  assert.ok(await page.locator('#ml.dropping').count() === 1, '놓을 곳 표시');
  assert.ok(await page.locator('#filedrop:visible').count() === 0, '창 위에서는 전체 화면 안내를 띄우지 않는다');
  await page.evaluate(([x, y]) => window.__fake.emit('files-dropped', { paths: ['/t/a.pdf', '/t/b.png', '/t/memo.txt'], x, y }), [r.x + 40, r.y + r.h - 20]); await sleep(600);
  assert.strictEqual(await page.locator('#ml [data-mi]').count(), 3, 'PDF·그림 2개만 들어간다(txt는 걸러짐)');
  assert.strictEqual(await page.locator('#ml.dropping').count(), 0, '놓으면 표시가 사라진다');
  assert.strictEqual(await page.locator('.tab').count(), 1, '새 탭으로 열리지 않는다');
  // 첫 줄 위에 놓으면 맨 앞에 들어간다
  const r0 = await box(page, '#ml [data-mi="0"]');
  await page.evaluate(([x, y]) => window.__fake.emit('files-dropped', { paths: ['/t/c.pdf'], x, y }), [r0.x + 40, r0.y + 2]); await sleep(500);
  assert.strictEqual(await page.locator('#ml [data-mi]').count(), 4);
  assert.match(await page.locator('#ml [data-mi="0"]').innerText(), /c\.pdf/, '놓은 자리(맨 앞)에 들어간다');
  // 지원하지 않는 파일만 놓으면 알려 준다
  await page.evaluate(() => window.__fake.emit('files-dropped', { paths: ['/t/memo.txt'], x: 10, y: 10 })); await sleep(300);
  assert.strictEqual(await page.locator('#ml [data-mi]').count(), 4); assert.match(await toastText(page), /PDF와 그림 파일만/);
  // 빼기: 줄을 고르고 Delete
  await page.locator('#ml [data-mi="1"]').focus(); await page.keyboard.press('Delete'); await sleep(200);
  assert.strictEqual(await page.locator('#ml [data-mi]').count(), 3);
  await page.keyboard.press('Escape'); await sleep(200);
  // 대화상자가 닫힌 뒤의 끌어놓기는 예전처럼 새 탭
  await page.evaluate(() => window.__fake.emit('files-dropped', { paths: ['/t/z.pdf'], x: 600, y: 30 })); await sleep(500);
  assert.strictEqual(await page.locator('.tab').count(), 2);
  // 그림→PDF 창은 그림만 받는다
  await page.evaluate(() => window.__modupdf.A.dlgImg2Pdf()); await page.waitForSelector('#ml');
  await page.evaluate(() => window.__fake.emit('files-dropped', { paths: ['/t/p1.png', '/t/p2.jpg', '/t/doc.pdf'], x: 10, y: 10 })); await sleep(600);
  assert.strictEqual(await page.locator('#ml [data-mi]').count(), 2, '그림 2개만');
  await page.keyboard.press('Escape');
}));

test('38 글자 선택: 선택 도구에서 글자를 끌면 선택되고 복사할 글자가 잡힌다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  await page.waitForSelector('.pbox.textmode .tl span'); await sleep(300);
  const sp = page.locator('.pbox.textmode .tl span'); const n = await sp.count(); assert.ok(n >= 2, `단어 층 ${n}`);
  const a = await sp.nth(0).boundingBox(), b = await sp.nth(Math.min(3, n - 1)).boundingBox();
  await page.mouse.move(a.x + 1, a.y + a.height / 2); await page.mouse.down();
  await page.mouse.move(b.x + b.width - 1, b.y + b.height / 2, { steps: 8 }); await page.mouse.up(); await sleep(150);
  const got = await page.evaluate(() => getSelection().toString());
  assert.ok(got.trim().length > 0, '끌었는데 선택된 글자가 없다');
}));

test('39 OCR 결과를 열린 문서에 바로 적용: 새 파일 없이 글자 선택·검색이 시작된다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app, '/t/scan.pdf');
  assert.strictEqual(await page.locator('.pbox .tl span').count(), 0, '스캔 문서는 처음엔 선택할 글자가 없다');
  await page.click('#tool [data-act=ocr]'); await page.waitForSelector('#modal .dlg');
  await page.check('[name=eng][value=windows]'); await page.click('#db1'); await page.waitForSelector('#modal >> text=글자 인식 완료');
  assert.strictEqual(await page.locator('#modal button:has-text("이 문서에 적용")').count(), 1);
  assert.strictEqual(await page.locator('#modal button:has-text("검색 가능한 새 PDF")').count(), 1, '새 파일로 내보내는 길도 그대로');
  await page.click('#modal button:has-text("이 문서에 적용")'); await sleep(600);
  assert.strictEqual(await cnt(app, 'ocr_apply'), 1);
  assert.strictEqual(await cnt(app, 'ocr_save_searchable_pdf'), 0, '새 파일 저장창 없이 적용된다');
  assert.strictEqual(await page.locator('#modal .dlg').count(), 0, '적용하면 창이 닫힌다');
  assert.match(await toastText(page), /글자 층을 얹었습니다/);
  // 글자 층이 생겨 끌어서 선택·복사할 수 있다
  await page.waitForSelector('.pbox.textmode .tl span'); await sleep(300);
  const sp = page.locator('.pbox.textmode .tl span'); assert.ok(await sp.count() >= 2);
  const a = await sp.nth(0).boundingBox(), b = await sp.nth(1).boundingBox();
  await page.mouse.move(a.x + 1, a.y + a.height / 2); await page.mouse.down();
  await page.mouse.move(b.x + b.width - 1, b.y + b.height / 2, { steps: 8 }); await page.mouse.up(); await sleep(150);
  assert.ok((await page.evaluate(() => getSelection().toString())).trim().length > 0, '적용한 글자를 끌어 선택할 수 있어야 한다');
  // 단어 위치를 주지 않는 엔진(로컬 모델 등)은 문서 적용 버튼이 없다
}));

const openTool = async (page, name) => { await page.click('#tool [data-act=tools]'); await page.waitForSelector('.tc'); await page.click(`.tc[data-arg="${name}"]`); };
const lastArgs = async (app, cmd) => (await calls(app, cmd)).at(-1)?.args;

test('40 모든 도구에 0.2.0 도구들이 묶음별로 보인다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await page.click('#tool [data-act=tools]'); await page.waitForSelector('.tc');
  const names = await page.locator('.tc b').allInnerTexts();
  for (const n of ['용지 크기·배율 바꾸기', '한 쪽을 구역별로 나누기', '목차별 나누기', '다른 PDF 겹쳐 넣기', '포함된 이미지 꺼내기', '문서 정보 보기·편집', '인쇄·복사 제한', '주석 모두 지우기', '두 문서 비교', '여러 파일 일괄 처리']) assert.ok(names.includes(n), `${n} 없음`);
  const cats = await page.locator('.tcat h4').allInnerTexts(); for (const k of ['쪽 다루기', '문서 관리', '비교·일괄']) assert.ok(cats.includes(k), `${k} 묶음 없음`);
}));

test('41 문서 정보: 읽은 값이 채워지고 적은 값만 새 파일에 넣고, 제목으로 이름을 짓는다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  await openTool(page, '문서 정보 보기·편집'); await page.waitForSelector('#it');
  assert.strictEqual(await page.inputValue('#ia'), '홍길동'); assert.match(await page.locator('#iold').innerText(), /2026-12-01/);
  await page.fill('#it', '계약서: 최종/본'); await page.fill('#ik', '계약, 2026'); await page.check('#itn');
  await page.click('#db1'); await sleep(500);
  const a = await lastArgs(app, 'save_document');
  assert.strictEqual(a.options.info.title, '계약서: 최종/본'); assert.strictEqual(a.options.info.keywords, '계약, 2026'); assert.strictEqual(a.options.stripHidden, false, '문서 정보를 넣을 때는 숨은 요소 제거를 끈다');
  assert.ok(/계약서_ 최종_본\.pdf$/.test(a.path), '파일 이름에 쓸 수 없는 글자는 바뀐다: ' + a.path);
}));

test('42 저장 창: 문서에 제목이 있으면 제목으로 이름 짓기 버튼이 나타난다', async c => run(c, { init: () => { window.__fake.titleName = '표준 계약서.pdf'; } }, async app => {
  const { page } = app; await openDoc(app); await page.click('#tool [data-act=save]'); await page.waitForSelector('#nm');
  await page.waitForSelector('#ntt', { state: 'visible' }); await page.click('#ntt'); assert.strictEqual(await page.inputValue('#nm'), '표준 계약서.pdf');
}));

test('43 인쇄·복사 제한: 권한 암호가 있어야 하고 모두 허용이면 막는다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  await openTool(page, '인쇄·복사 제한'); await page.waitForSelector('#po');
  await page.check('#pc'); await page.check('#pe'); await page.click('#db1'); await sleep(200); assert.match(await toastText(page), /하나 이상 풀어/);
  await page.uncheck('#pc'); await page.uncheck('#pe'); await page.click('#db1'); await sleep(200); assert.match(await toastText(page), /권한 암호를 입력/);
  await page.fill('#po', 'abc123'); await page.fill('#po2', 'zzz'); await page.click('#db1'); await sleep(200); assert.match(await toastText(page), /두 칸이 다릅니다/);
  assert.strictEqual(await cnt(app, 'save_document'), 0);
  await page.fill('#po2', 'abc123'); await page.click('#db1'); await sleep(500);
  const a = await lastArgs(app, 'save_document');
  assert.deepStrictEqual(a.options.permissions, { allowPrint: true, allowCopy: false, allowEdit: false });
  assert.deepStrictEqual(a.options.password, { user: '', owner: 'abc123' });
}));

test('44 주석 모두 지우기: 주석 수를 알려 주고 stripAnnotations로 새 파일을 만든다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  await openTool(page, '주석 모두 지우기'); await page.waitForSelector('#modal .dlg'); assert.match(await page.locator('#modal').innerText(), /주석 1개/);
  await page.click('#db1'); await sleep(500);
  const a = await lastArgs(app, 'save_document'); assert.strictEqual(a.options.stripAnnotations, true); assert.strictEqual(a.options.stripHidden, false); assert.match(a.path, /_주석없음\.pdf$/);
}));

test('45 용지 바꾸기: 새 탭에 새 문서를 만들고 원본은 그대로, 비율은 범위를 지킨다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); const before = await page.locator('.tab').count();
  await openTool(page, '용지 크기·배율 바꾸기'); await page.waitForSelector('#rp');
  await page.selectOption('#rp', 'scale'); await page.fill('#rs', '5'); await page.click('#db1'); await sleep(200); assert.match(await toastText(page), /10~400/); assert.strictEqual(await cnt(app, 'resize_document'), 0);
  await page.selectOption('#rp', 'letter'); await page.selectOption('#scope', 'cur'); await page.click('#db1'); await sleep(600);
  const a = await lastArgs(app, 'resize_document'); assert.strictEqual(a.spec.paper, 'letter'); assert.strictEqual(a.pageIds.length, 1);
  assert.strictEqual(await page.locator('.tab').count(), before + 1);
}));

test('46 구역 나누기: 좌우 2칸이면 쪽이 둘로 늘고 되돌릴 수 있다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  await openTool(page, '한 쪽을 구역별로 나누기'); await page.waitForSelector('#rg');
  assert.strictEqual(await page.locator('#rv i').count(), 1, '좌우 2칸이면 세로 점선 하나');
  await page.selectOption('#rg', '2x2'); assert.strictEqual(await page.locator('#rv i').count(), 2);
  await page.selectOption('#rg', '2x1'); await page.check('#rl'); await page.selectOption('#scope', 'cur'); await page.click('#db1'); await sleep(500);
  const a = await lastArgs(app, 'pages_split_regions'); assert.deepStrictEqual([a.cols, a.rows, a.rtl, a.pageIds.length], [2, 1, true, 1]);
  assert.strictEqual(await page.evaluate(() => window.__modupdf.S.docs[0].st.pages.length), 4, '3쪽 중 1쪽이 둘이 돼 4쪽');
  assert.match(await toastText(page), /1쪽을 2쪽으로 나눴습니다/);
}));

test('47 목차별 나누기: 나누기 창에서 목차 방식을 고르면 chapters 규격으로 미리보기를 계산한다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  await openTool(page, '목차별 나누기'); await page.waitForSelector('#pv .out'); await sleep(400);
  assert.strictEqual(await page.locator('[name=sm][value=chap]').isChecked(), true);
  const a = await lastArgs(app, 'split_plan'); assert.deepStrictEqual(a.spec, { kind: 'chapters', level: 1 });
  await page.selectOption('#cl', '2'); await sleep(500); assert.strictEqual((await lastArgs(app, 'split_plan')).spec.level, 2);
  assert.strictEqual(await page.locator('#pv .out').count(), 2);
}));

test('48 이미지 꺼내기: 개수를 보여 주고 폴더에 저장하며, 그림이 없으면 막는다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  await openTool(page, '포함된 이미지 꺼내기'); await page.waitForSelector('#isum b'); assert.match(await page.locator('#isum').innerText(), /그림 3개.*2개/);
  await page.check('[name=if][value=jpg]'); await page.selectOption('#ms', '200'); await sleep(400); await page.click('#db1'); await sleep(600);
  const a = await lastArgs(app, 'extract_images'); assert.deepStrictEqual([a.format, a.minSide, a.dir], ['jpg', 200, '/out']); assert.match(await toastText(page), /그림 2개를 저장/);
  await page.evaluate(() => { window.__fake.noImages = true; }); await openTool(page, '포함된 이미지 꺼내기'); await sleep(500);
  assert.strictEqual(await page.locator('#db1').isDisabled(), true); assert.match(await page.locator('#isum').innerText(), /꺼낼 그림이 없습니다/);
}));

test('49 PDF 겹치기: 파일을 골라야 하고 위·아래, 첫 쪽만 옵션이 저장 옵션에 담긴다', async c => run(c, { init: () => { window.__fake.pickOpen = ['/t/양식지.pdf']; } }, async app => {
  const { page } = app; await page.evaluate(() => { window.__fake.pickOpen = ['/t/계약서.pdf']; }); await openDoc(app);
  await openTool(page, '다른 PDF 겹쳐 넣기'); await page.waitForSelector('#sf'); await page.click('#db1'); await sleep(200); assert.match(await toastText(page), /먼저 골라/);
  await page.evaluate(() => { window.__fake.pickOpen = ['/t/양식지.pdf']; }); await page.click('#sf'); await sleep(200); assert.match(await page.locator('#sn').innerText(), /양식지\.pdf/);
  await page.fill('#sp', '2'); await page.check('[name=sw][value=under]'); await page.check('[name=sr][value=first]'); await page.click('#db1'); await sleep(500);
  const a = await lastArgs(app, 'save_document'); assert.deepStrictEqual(a.options.stamp, { path: '/t/양식지.pdf', page: 2, under: true, firstOnly: true });
}));

test('50 두 문서 비교: B를 고르고 비교하면 바뀐 쪽 목록과 글자·그림 차이가 보인다', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app); await openDoc(app, '/t/다른문서.pdf'); await page.click('.tab >> nth=0'); await sleep(200);
  await openTool(page, '두 문서 비교'); await page.waitForSelector('#cb'); assert.strictEqual(await page.locator('#cb option').count(), 1, 'A를 뺀 열린 문서만');
  await page.click('#db1'); await page.waitForSelector('#csum'); assert.match(await page.locator('#csum').innerText(), /바뀐 쪽 1, 추가된 쪽 1/);
  assert.strictEqual(await page.locator('#crow .crow').count(), 3);
  let f = await lastArgs(app, 'compare_detail'); assert.deepStrictEqual([f.pageA, f.pageB], [null, 2], '처음 바뀐 쪽(추가된 쪽)을 바로 보여 준다'); await page.click('#crow [data-ci="2"]'); await page.waitForSelector('#cdet .dtext .d-del'); assert.match(await page.locator('#cdet .dtext .d-del').innerText(), /100만원/); assert.match(await page.locator('#cdet .dtext .d-ins').innerText(), /200만원/);
  assert.strictEqual(await page.locator('#cdet img').count(), 1);
  const a = await lastArgs(app, 'compare_detail'); assert.deepStrictEqual([a.pageA, a.pageB], [2, 3]);
}));

test('55 파일로 시작해 3초를 넘기면 구간별 시간을 알려 준다', async c => run(c, { init: () => { window.__fake.launch = ['/t/계약서.pdf']; window.__fake.uptimes = [5200, 6100, 7000]; } }, async app => {
  await app.page.waitForSelector('text=여는 데 7.0초 · 화면 준비 5.2초 · 파일 읽기 0.9초 · 첫 쪽 그리기 0.9초');
}));

test('56 파일로 시작해 3초 안에 열리면 시간 안내를 띄우지 않는다', async c => run(c, { init: () => { window.__fake.launch = ['/t/계약서.pdf']; window.__fake.uptimes = [900, 1100, 1300]; } }, async app => {
  await app.page.waitForSelector('.tab.on'); await sleep(500);
  assert.strictEqual(await app.page.locator('text=여는 데').count(), 0);
}));

test('51 일괄 처리: 파일을 넣고 작업을 고르면 batch_run으로 보내고 실패한 파일은 이유와 함께 알린다', async c => run(c, { init: () => { window.__fake.pickOpen = ['/t/a.pdf', '/t/b.pdf', '/t/bad.pdf']; } }, async app => {
  const { page } = app;
  await openTool(page, '여러 파일 일괄 처리'); await page.waitForSelector('#ml'); assert.strictEqual(await page.locator('#db1').isDisabled(), true);
  await page.click('#madd'); await sleep(300); assert.strictEqual(await page.locator('#ml [data-mi]').count(), 3);
  assert.strictEqual(await page.locator('#db1').isDisabled(), true, '작업을 하나도 안 골랐으면 시작할 수 없다');
  // 긴 파일 이름이 있어도 창이 옆으로 밀리지 않는다
  await page.evaluate(() => { window.__fake.pickOpen = ['/t/01-2.SSO_개인정보수집이용동의서(Personal_Information_Collection_and_Use_Consent_Form)_최종_확인본.pdf']; });
  await page.click('#madd'); await sleep(300);
  const wide = await page.evaluate(() => { const c = document.querySelector('#modal .c'); return c.scrollWidth - c.clientWidth; });
  assert.ok(wide <= 0, `창이 ${wide}px 넘침`);
  await page.click('#ml [data-rm="3"]');
  await page.check('#bw'); await page.fill('#bwt', '사본'); await page.check('#bco'); await page.selectOption('#bc', 'mid'); await page.selectOption('#br', '90'); await page.fill('#bs', '_처리'); await page.check('#bt');
  assert.strictEqual(await page.locator('#db1').isDisabled(), false); await page.click('#db1'); await page.waitForSelector('text=일괄 처리 완료');
  const a = await lastArgs(app, 'batch_run'); assert.strictEqual(a.paths.length, 3); assert.strictEqual(a.dir, '/out');
  assert.strictEqual(a.spec.options.watermark.text, '사본'); assert.deepStrictEqual(a.spec.options.compress, { imageDpi: 150, jpegQuality: 75 });
  assert.deepStrictEqual([a.spec.suffix, a.spec.rotate, a.spec.nameFromTitle], ['_처리', 90, true]);
  const t = await page.locator('#modal').innerText(); assert.match(t, /2개 완료/); assert.match(t, /1개 실패/); assert.match(t, /PDF 형식으로 읽을 수 없습니다/);
  // 파일을 끌어다 놓아도 바로 들어간다는 건 37번이 확인한다. 열기 암호는 값이 있어야 시작
}));

test('52 제목줄: 해·달 버튼은 테마만 바꾸고, 설정은 톱니바퀴로 따로 있다', async c => run(c, {}, async app => {
  const { page } = app; const theme = () => page.evaluate(() => document.documentElement.dataset.theme);
  const t = page.locator('#title [data-act=toggleTheme]'); assert.strictEqual(await theme(), 'light'); assert.strictEqual(await t.getAttribute('aria-label'), '어두운 화면으로');
  await t.click(); await sleep(200); assert.strictEqual(await theme(), 'dark'); assert.strictEqual(await t.getAttribute('aria-label'), '밝은 화면으로'); assert.strictEqual(await page.locator('#modal .dlg').count(), 0, '설정 창은 열리지 않는다');
  assert.strictEqual((await calls(app, 'settings_set')).at(-1).args.settings.theme, 'dark');
  await t.click(); await sleep(200); assert.strictEqual(await theme(), 'light');
  await page.click('#title [data-act=settings]'); await page.waitForSelector('#sysTheme'); await page.click('#sysTheme'); await sleep(200);
  assert.strictEqual((await calls(app, 'settings_set')).at(-1).args.settings.theme, 'system'); await page.click('#sysTheme'); await sleep(200);
  assert.strictEqual((await calls(app, 'settings_set')).at(-1).args.settings.theme, 'light'); await page.keyboard.press('Escape'); await t.click(); await sleep(200);
  assert.strictEqual(await t.getAttribute('aria-label'), '밝은 화면으로', '설정 창을 다녀와도 버튼이 따라간다');
  assert.notStrictEqual(await t.innerHTML(), await page.locator('#title [data-act=settings]').innerHTML());
}));

test('53 삽입 탭 "글자 입력": 쪽을 클릭하면 그 자리에서 타이핑해 넣고, Esc는 취소', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  await page.keyboard.press('F9'); await sleep(200); await page.click('#insp [data-act=addText]'); await page.waitForSelector('#placehint');
  const box = await page.locator('#stage .pg, #stage [data-page]').first().boundingBox();
  await page.mouse.click(box.x + box.width * .3, box.y + 120); await page.waitForSelector('#typein');
  await sleep(150); await page.keyboard.type('receipt 12'); await page.keyboard.press('Enter'); await sleep(400);
  assert.strictEqual(await page.locator('#typein').count(), 0);
  const a = (await calls(app, 'overlay_add')).at(-1); assert.ok(a, 'overlay_add 호출'); const o = a.args.overlay; assert.strictEqual(o.text, 'receipt 12'); assert.strictEqual(o.fromStart, undefined);
  const n = (await calls(app, 'overlay_add')).length;
  await page.click('#insp [data-act=addText]'); await page.mouse.click(box.x + box.width * .5, box.y + 200); await page.waitForSelector('#typein'); await sleep(150); await page.keyboard.type('no'); await page.keyboard.press('Escape'); await sleep(300);
  assert.strictEqual((await calls(app, 'overlay_add')).length, n, 'Esc는 넣지 않는다');
}));

test('54 삽입 탭: 한곳에서 넣고, 글자는 크기·색·굵기를 바꾼다. 좁은 창에서도 저장 버튼이 보인다', async c => run(c, { viewport: { width: 1024, height: 700 } }, async app => {
  const { page } = app; await openDoc(app);
  const tabs = await page.locator('#tool .seg button').allInnerTexts(); assert.deepStrictEqual(tabs.map(x => x.trim()), ['보기', '페이지 정리', '마스킹', '서명·도장', '삽입']);
  for (const k of ['F5', 'F6', 'F7', 'F8', 'F9']) { await page.keyboard.press(k); await sleep(200); const b = await page.locator('#tool [data-act=save]').boundingBox(); assert.ok(b && b.x + b.width <= 1024, `${k} 저장 버튼이 잘림`); }
  const names = await page.locator('#insp button').allInnerTexts(); for (const n of ['글자 입력', '이미지 넣기', '형광펜', '메모', '오늘 날짜', '체크 표시', '워터마크', '쪽 번호']) assert.ok(names.some(x => x.trim() === n), n + ' 없음');
  await page.click('#insp [data-act=addMark][data-arg=date]'); await page.waitForSelector('#placehint'); await page.keyboard.press('Enter'); await sleep(500);
  await page.waitForSelector('#tsz'); await page.selectOption('#tsz', '24'); await sleep(300); await page.selectOption('#tco', '#c4141b'); await sleep(300); await page.check('#insp [data-txt=bold]'); await sleep(400);
  const o = await page.evaluate(() => window.__modupdf.S.docs[0].st.pages[0].overlays.find(x => x.type === 'text'));
  assert.deepStrictEqual([o.fontSizePt, o.color, o.bold], [24, '#c4141b', true]);
}));

test('90 표 → Excel: 영역 끌기, 열 경계 넣기, 저장 / Office 변환 호출', async c => run(c, {}, async app => {
  const { page } = app; await openDoc(app);
  const tool = async name => { await page.evaluate(n => window.__runTool(n), name); await sleep(400); };
  await page.evaluate(async () => { window.__runTool = (await import('./js/tools.js')).runTool; });
  await tool('표 → Excel');
  const b = await box(page, '#tsel');
  await page.mouse.move(b.x + b.width * 0.1, b.y + b.height * 0.1); await page.mouse.down();
  await page.mouse.move(b.x + b.width * 0.9, b.y + b.height * 0.24, { steps: 5 }); await page.mouse.up(); await sleep(300);
  assert.strictEqual(await page.locator('#tout td').count(), 4);
  await page.mouse.click(b.x + b.width * 0.7, b.y + b.height * 0.15); await sleep(300);
  assert.strictEqual(await page.locator('#tout td').count(), 6, '열 경계가 하나 늘어야 함');
  if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
  await page.click('#db1'); await sleep(300);
  assert.strictEqual(await cnt(app, 'table_save'), 1);
  await tool('기울어진 스캔 바로잡기'); await page.selectOption('#dm', 'manual'); await page.fill('#da', '2.5'); await page.selectOption('#scope', 'all'); await page.click('#db1'); await sleep(400);
  assert.strictEqual((await calls(app, 'pages_deskew'))[0].args.angle, -2.5);
  await tool('PDF → Word'); await tool('PDF → PowerPoint');
  assert.strictEqual(await cnt(app, 'doc_to_docx'), 1); assert.strictEqual(await cnt(app, 'doc_to_pptx'), 1);
}));

test('15 썸네일 Ctrl·Shift 선택과 다른 문서에 복사·붙여넣기', async c => run(c, {}, async app => {
  const { page } = app; await openMany(app, ['a.pdf', 'b.pdf']);
  const sel = () => page.locator('.sthumb.sel').count();
  const n = await page.locator('.sthumb').count();
  await page.click('.sthumb >> nth=0'); assert.strictEqual(await sel(), 1);
  await page.click('.sthumb >> nth=2', { modifiers: ['Control'] }); assert.strictEqual(await sel(), 2);
  await page.click('.sthumb >> nth=2', { modifiers: ['Control'] }); assert.strictEqual(await sel(), 1);
  await page.click('.sthumb >> nth=0');
  await page.click('.sthumb >> nth=2', { modifiers: ['Shift'] }); assert.strictEqual(await sel(), 3);
  await page.keyboard.press('Control+c'); await sleep(200);
  await page.click('.tab >> nth=0'); await sleep(200);
  const before = await page.locator('.sthumb').count();
  await page.keyboard.press('Control+v'); await sleep(300);
  assert.strictEqual(await page.locator('.sthumb').count(), before + 3);
  assert.strictEqual(await sel(), 3);
  assert.deepStrictEqual(await page.locator('.sthumb.sel').evaluateAll(a => a.map(x => +x.dataset.idx)), [before, before + 1, before + 2]);
  assert.ok(n >= 3);
  await page.keyboard.press('Delete'); await sleep(300);
  assert.strictEqual(await page.locator('.sthumb').count(), before);
  await page.keyboard.press('F6'); await sleep(200);
  await page.keyboard.press('Control+a'); await page.keyboard.press('Control+c'); await sleep(200);
  await page.keyboard.press('Control+v'); await sleep(300);
  assert.strictEqual(await page.locator('.card').count(), before * 2);
}));

test('16 클립보드 그림 붙여넣기: 본문은 쪽 위, 정리는 새 쪽', async c => run(c, {}, async app => {
  const { page } = app; await openMany(app, ['a.pdf']);
  await page.evaluate(() => { window.__fake.clipImage = true; });
  const n = await page.locator('.sthumb').count();
  await page.click('#stage'); await page.keyboard.press('Control+v'); await sleep(400);
  assert.strictEqual((await calls(app, 'clipboard_image')).at(-1).args.asPage, false);
  assert.strictEqual(await cnt(app, 'overlay_add'), 1);
  assert.strictEqual(await page.locator('.sthumb').count(), n);
  await page.keyboard.press('F6'); await sleep(200);
  await page.keyboard.press('Control+v'); await sleep(400);
  assert.strictEqual(await page.locator('.card').count(), n + 1);
}));

test('17 캡쳐에서 보낸 그림: 새 문서 또는 맨 뒤에 추가', async c => run(c, {}, async app => {
  const { page } = app; await openMany(app, ['a.pdf']);
  const docs = () => page.evaluate(() => window.__modupdf.S.docs.length);
  const n = await page.locator('.sthumb').count();
  await page.evaluate(() => window.__fake.emit('capture-open', { path: '/t/cap.png', mode: 'add' })); await sleep(500);
  assert.strictEqual(await page.locator('.sthumb').count(), n + 1);
  assert.strictEqual(await docs(), 1);
  await page.evaluate(() => window.__fake.emit('capture-open', { path: '/t/cap2.png', mode: 'new' })); await sleep(500);
  assert.strictEqual(await docs(), 2);
}));

module.exports = T;
