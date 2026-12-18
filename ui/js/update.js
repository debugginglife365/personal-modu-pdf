// 업데이트: 시작할 때 확인만 한다. 내려받기와 설치는 사용자가 버튼을 눌렀을 때만.
import { $, esc, num } from './util.js';
import { S, hooks, shownDocs, isDirty } from './state.js';
import { inv, errText, listen } from './api.js';
import { toast, openDlg, closeDlg } from './kit.js';
import { B } from './icons.js';

const U = () => S.update;
export const unavailableText = '업데이트 확인을 사용할 수 없음';

/** 업데이트 확인. manual=설정의 버튼으로 눌렀을 때만 결과(오류 포함)를 보여 준다 */
export async function checkUpdate(manual) {
  const u = U(); if (u.checking) return u.checking;   // 진행 중인 확인이 있으면 그 결과를 기다린다
  const run = (async () => {
  try {
    const r = await inv('update_check');
    u.unavailable = false;
    if (r.available) { if (u.state === 'none') u.state = 'found'; u.version = r.version; u.notes = r.notes || ''; hooks.renderTitle(); if (!manual) toast(`새 버전 ${r.version}이 있습니다. 위쪽 "업데이트" 버튼을 누르세요`); }
    return r;
  } catch (e) {
    if (e.code === 'INVALID_ARG') u.unavailable = true;   // 저장소 미설정: 조용히 "사용할 수 없음"
    return manual ? { error: e.code === 'INVALID_ARG' ? unavailableText : errText(e) } : null;
  } finally { u.checking = false; }
  })();
  u.checking = run;
  return run;
}
export async function initUpdates() {
  await listen('update-available', p => { const u = U(); if (u.state === 'none') { u.state = 'found'; u.version = p.version; u.notes = p.notes || ''; hooks.renderTitle(); toast(`새 버전 ${p.version}이 있습니다. 위쪽 "업데이트" 버튼을 누르세요`); } });
  await listen('update-progress', p => { const u = U(); if (u.state !== 'loading') return; u.downloaded = p.downloaded; u.total = p.total || 0; renderUpdate(); hooks.renderTitle(); });
  /* 시작 확인은 엔진(Rust)이 설정을 보고 직접 한다. 결과는 update-available 이벤트로 온다 */
}
export const pct = () => (U().total ? Math.min(100, Math.round((U().downloaded / U().total) * 100)) : 0);
export const titleLabel = () => ({ found: '업데이트', loading: `내려받는 중 ${pct()}%`, ready: '업데이트 설치' }[U().state]);

export function renderUpdate() {
  const el = $('#update'), u = U();
  el.style.display = u.open && u.state !== 'none' ? 'block' : 'none';
  if (el.style.display === 'none') return;
  const cur = S.info.version || '';
  const head = `<div style="display:flex;align-items:center"><b>새 버전 ${esc(u.version)}</b><span class="sp"></span><span class="sub">현재 ${esc(cur)}</span></div>`;
  if (u.state === 'found') el.innerHTML = head + `${u.notes ? `<div class="notes">${esc(u.notes)}</div>` : ''}<p class="sub">업데이트 확인과 내려받기에만 네트워크를 씁니다. 문서와 서명은 보내지 않습니다.</p><div class="row">${B('releases', { t: '릴리스 목록', c: '' })}${B('upLater', { t: '나중에', c: '' })}${B('upNow', { t: '지금 업데이트', c: 'pri' })}</div>`;
  if (u.state === 'loading') el.innerHTML = head + `<div class="bar" role="progressbar" aria-valuenow="${pct()}"><i style="width:${pct()}%"></i></div><p class="sub">내려받는 중 ${num(pct())}% · 작업은 계속할 수 있습니다</p>`;
  if (u.state === 'ready') el.innerHTML = head + `<p>내려받았습니다. 설치하면 앱이 다시 시작됩니다. 누르기 전에는 설치하지 않습니다.</p><div class="row">${B('upLater', { t: '나중에', c: '' })}${B('upRestart', { t: '설치하고 다시 시작', c: 'pri' })}</div>`;
}
export function toggleUpdate() { U().open = !U().open; renderUpdate(); }
export function upLater() { U().open = false; renderUpdate(); toast('위쪽 "업데이트" 버튼으로 언제든 다시 열 수 있습니다'); }
export async function upNow() {
  const u = U(); u.state = 'loading'; u.downloaded = 0; u.total = 0; renderUpdate(); hooks.renderTitle();
  try { await inv('update_download'); u.state = 'ready'; u.open = true; }
  catch (e) { u.state = 'found'; toast(`내려받지 못했습니다: ${errText(e)}`, null, null, 5000); }
  renderUpdate(); hooks.renderTitle();
}
export function upRestart() {
  const dirty = shownDocs().filter(isDirty);
  if (dirty.length) {
    openDlg({ title: '저장하지 않은 작업이 있습니다', sm: 1, body: `<p>${dirty.map(d => `<b>${esc(d.st.name)}</b>`).join(', ')} 문서가 아직 저장되지 않았습니다. 저장하기 전에는 다시 시작하지 않습니다.</p>`,
      buttons: [{ t: '취소' }, { t: '저장하러 가기', c: 'pri', f: () => { closeDlg(); U().open = false; renderUpdate(); S.active = dirty[0].id; hooks.render(); hooks.saveDialog(); } }] });
    return;
  }
  inv('update_install').catch(e => toast(`설치하지 못했습니다: ${errText(e)}`, null, null, 5000));
}
