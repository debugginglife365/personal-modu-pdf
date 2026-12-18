// 실제 앱(디버그 빌드)의 화면 안에서 실행되는 점검 스크립트. run.sh가 맨 앞에 CFG를 붙여 MODUPDF_E2E_JS로 넘긴다.
(async () => {
  const T = window.__TAURI__, inv = (c, a) => T.core.invoke(c, a), M = window.__modupdf, S = M.S, A = M.A;
  const sleep = ms => new Promise(r => setTimeout(r, ms)), $ = s => document.querySelector(s);
  const log = m => inv('debug_log', { msg: m }).catch(() => {});
  const shot = async n => { await sleep(500); await inv('debug_shot', { name: `${CFG.tag}_${n}` }); };
  const until = async (f, ms = 15000) => { const t = Date.now(); while (Date.now() - t < ms) { try { const r = f(); if (r) return r; } catch { /* 계속 */ } await sleep(100); } throw new Error('시간 초과: ' + f); };
  const step = async (name, fn) => { try { await fn(); await log('OK   ' + name); } catch (e) { await log('FAIL ' + name + ' :: ' + (e && e.message || e)); await shot('fail_' + name.replace(/\W+/g, '_')); } };
  const closeDlg = async () => { if ($('#modal .dlg')) { document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true })); await sleep(200); } };
  const F = n => `${CFG.fix}/${n}`;
  await inv('debug_allow', { files: ['korean.pdf', 'scan.pdf', 'rotated.pdf', 'encrypted.pdf', 'big150.pdf'].map(F), dirs: [CFG.fix] });
  document.documentElement.dataset.theme = CFG.theme; S.settings.theme = CFG.theme;
  await log(`== ${CFG.tag} ${innerWidth}x${innerHeight} theme=${CFG.theme}`);
  await step('home', async () => { await shot('01_home'); });
  await step('open korean', async () => { await M.openPaths([F('korean.pdf')]); await until(() => S.docs.length === 1 && document.querySelectorAll('.pbox[data-on] img.pg:not([hidden])').length >= 1); await shot('02_open_viewer'); });
  await step('open rotated + organize', async () => {
    await M.openPaths([F('rotated.pdf')]); await until(() => S.docs.length === 2);
    A.mode('organize'); await until(() => document.querySelectorAll('.card img').length >= 3); await sleep(800);
    const rots = S.docs[1].st.pages.map(p => p.rot).join(','); await log('  rotated pdf page rot = ' + rots);
    A.selAll(); await shot('03_organize');
  });
  await step('mask auto find', async () => {
    A.closeTab(S.docs[1].id); await sleep(500); S.active = S.docs[0].id; A.mode('mask'); await sleep(800);
    A.autoFind(); await until(() => S.docs[0].cands && S.docs[0].cands.list.length > 0); await log('  후보 ' + S.docs[0].cands.list.length + '곳'); await sleep(600); await shot('04_mask_candidates');
  });
  await step('apply + safe save', async () => {
    await A.candApply(); await sleep(800); await shot('05_masked');
    A.save(); await until(() => $('#rasterNote')); await shot('06_save_dialog');
    $('#modal footer .pri').click(); await until(() => $('#verify'), 60000);
    await log('  검증: ' + $('#verify').innerText.replace(/\s+/g, ' ')); await shot('07_safe_save_result'); await closeDlg();
  });
  await step('sign', async () => {
    A.mode('sign'); await sleep(600); A.dlgSign(); await until(() => $('#stabs')); $('[data-st="type"]').click(); await sleep(200);
    const tn = $('#tn'); tn.value = '홍길동'; tn.dispatchEvent(new Event('input', { bubbles: true })); await sleep(300); await shot('08_sign_dialog');
    $('#modal footer .pri').click(); await until(() => S.docs[0].st.pages.some(p => p.overlays.some(o => o.type === 'image')), 8000); await sleep(600); await shot('09_sign_placed');
  });
  await step('split dialog', async () => { A.mode('viewer'); await sleep(400); A.dlgSplit(); await until(() => document.querySelector('#pv .out')); await shot('10_split'); await closeDlg(); });
  await step('open scan + ocr dialog', async () => {
    await M.openPaths([F('scan.pdf')]); await until(() => S.docs.length === 2); await sleep(800);
    A.dlgOcr(); await until(() => $('#engd')); await shot('11_ocr_dialog');
    $('#ex').click(); await sleep(500); await until(() => $('#engd'));
    const r = document.querySelector('[name=eng][value=claude]'); r.click(); r.dispatchEvent(new Event('change', { bubbles: true })); await sleep(300);
    $('#key').value = 'sk-ant-not-a-real-key-e2e'; await shot('12_ocr_external_settings');
    $('#modal footer .pri').click(); await until(() => $('#extwarn')); await log('  경고: ' + $('#extwarn').innerText.replace(/\s+/g, ' ').slice(0, 160)); await shot('13_ocr_plan_confirm');
    document.querySelector('#db0').click(); await sleep(300);
    await log('  전송 확인 단계에서 취소함(실제 전송 없음). 헤더 문구=' + $('#priv').innerText);
    document.dispatchEvent(new Event('x')); await A.settings(); await until(() => $('#exs')); $('#exs').click(); await sleep(500); await closeDlg();
  });
  await step('password pdf', async () => {
    M.openPaths([F('encrypted.pdf')]); await until(() => $('#pw')); await shot('14_password'); $('#pw').value = '1234'; $('#modal footer .pri').click(); await until(() => S.docs.some(d => d.st.encrypted));
  });
  await step('big 150 pages', async () => {
    const t0 = performance.now(); await M.openPaths([F('big150.pdf')]); await until(() => S.docs.at(-1).st.pages.length === 150); await sleep(1500);
    await log(`  150쪽 열기 ${Math.round(performance.now() - t0)}ms, 그려진 쪽 ${document.querySelectorAll('.pbox[data-on]').length}`);
    $('#stage').scrollTop = 1e9; await sleep(1500); await log('  끝으로 스크롤 후 그려진 쪽 ' + document.querySelectorAll('.pbox[data-on]').length); await shot('15_big150_end');
  });
  await step('tools page + settings', async () => { A.tools(); await sleep(600); await shot('16_tools'); A.tools(); await sleep(300); await A.settings(); await until(() => $('#chk')); await shot('17_settings'); await closeDlg(); });
  await log('DONE');
  await inv('debug_exit');
})();
