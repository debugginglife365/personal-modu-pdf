// 가리기(마스킹): 가림 색, 단어 찾기, 개인정보 자동 찾기, 후보 확인 뒤 적용
import { $, esc, num } from './util.js';
import { S, D, hooks, vis, pageById, findOverlay, maskCount, curPage } from './state.js';
import { inv, errText } from './api.js';
import { toast, undoToast } from './kit.js';
import { overlapRatio } from './geom.js';
import { paintPage, V } from './viewer.js';
import { mutate, refresh } from './docs.js';
import { B } from './icons.js';

const KIND = { word: '단어', rrn: '주민등록번호', phone: '전화번호', email: '이메일', account: '계좌번호', card: '카드번호', biz: '사업자등록번호', license: '운전면허번호', passport: '여권번호' };
const COLORS = [['#000000', '검정'], ['#ffffff', '흰색'], ['mosaic', '모자이크']];

export function maskInspector(d) {
  const sel = S.sel && findOverlay(); const selMask = sel && sel.o.type === 'mask';
  if (d.cands) {
    const c = d.cands, on = c.on.size, scans = c.scan.map(id => vis(d).findIndex(p => p.id === id) + 1).filter(Boolean);
    return `<h4>찾은 후보 <b>${num(on)}/${num(c.list.length)}</b></h4><p class="sub" style="margin:0 0 8px">아래 목록에서 진한 항목(쪽 위의 빨간 점선)만 가립니다. 회색 점선은 제외합니다.</p><div class="row">${B('candCancel', { t: '취소', c: '' })}${B('candApply', { t: `${num(on)}곳 가리기`, c: 'pri', dis: !on })}</div>
    ${scans.length ? `<p class="note warn" id="scanwarn">${scans.join(', ')}쪽은 스캔 그림이라 자동으로 찾지 못합니다. 직접 확인해 주세요.</p>` : '<p></p>'}<div class="row" style="margin-bottom:6px">${B('candAll', { t: '전체 선택', c: '' })}${B('candNone', { t: '전체 해제', c: '' })}</div>
    ${c.list.map(x => `<button class="tg ${c.on.has(x.id) ? 'on' : ''}" data-act="candToggle" data-arg="${x.id}" aria-pressed="${c.on.has(x.id)}"><span>${vis(d).findIndex(p => p.id === x.pageId) + 1}쪽 · ${KIND[x.kind] || x.kind}<small>${esc(x.preview)}</small></span></button>`).join('') || '<p class="sub">찾은 항목이 없습니다.</p>'}`;
  }
  const total = maskCount(d), cp = curPage(d);
  return `<h4>가림 색</h4><div class="seg">${COLORS.map(x => `<button style="flex:1;padding:3px" class="${S.maskColor === x[0] ? 'on' : ''}" data-act="maskColor" data-arg="${x[0]}" aria-pressed="${S.maskColor === x[0]}">${x[1]}</button>`).join('')}</div>
  <h4>단어 입력해 모두 가리기</h4><div style="display:flex;gap:6px"><input type="text" id="word" placeholder="예: 홍길동 (쉼표로 여러 개)" aria-label="가릴 단어" style="flex:1;min-width:0">${B('wordFind', { t: '찾기', c: '' })}</div>
  <h4>빠르게 찾기</h4>${B('autoFind', { i: 'search', t: '개인정보 자동 찾기', c: 'pri full' })}<p class="sub">주민번호·전화·이메일·계좌·카드·사업자번호·면허·여권. 바로 가리지 않고 먼저 목록을 보여 줍니다.</p>
  <h4>선택한 가림</h4>${selMask ? `<div class="row">${B('everyPage', { t: '모든 쪽에 반복', c: '' })}${B('delObj', { t: '지우기', c: 'danger' })}</div>` : '<p class="sub">가림 상자를 누르면 옮기거나 크기를 바꿀 수 있습니다.</p>'}
  <h4>가림 ${num(total)}곳</h4>${B('clearPage', { t: '이 쪽 가림 모두 지우기', c: 'full', dis: !cp?.overlays.some(o => o.type === 'mask') })}
  <p class="note" style="margin-top:14px">저장하면 문서 전체를 그림으로 다시 만들어 가린 글자를 완전히 없앱니다. 원본 파일은 그대로 둡니다.</p>`;
}

/** 이미 있는 가림상자가 후보의 대부분을 덮으면 중복으로 본다 */
const covered = (rects, boxes) => rects.every(r => boxes.some(b => overlapRatio(r, b) >= .8));
export function processFind(d, res, label) {
  const list = []; let skipped = 0;
  for (const c of res.candidates) {
    const p = pageById(d, c.pageId); if (!p || p.deleted) continue;
    const masks = p.overlays.filter(o => o.type === 'mask').map(o => o.rect);
    if (covered(c.rects, masks)) { skipped++; continue; }
    if (list.some(o => o.pageId === c.pageId && covered(c.rects, o.rects))) { skipped++; continue; }
    list.push(c);
  }
  S.sel = null;
  if (!list.length) {
    d.cands = null; hooks.render();
    toast(skipped ? '새로 가릴 곳이 없습니다 (이미 모두 가렸습니다)' : `${label} 찾은 항목이 없습니다${res.pagesWithoutText.length ? ' (스캔 쪽은 손으로 가려 주세요)' : ''}`);
    return;
  }
  d.cands = { list, on: new Set(list.map(c => c.id)), scan: res.pagesWithoutText || [] };
  hooks.render(); toast(`후보 ${num(list.length)}곳을 찾았습니다. 확인 후 '가리기'를 누르세요`);
}
export async function autoFind() {
  const d = D(); if (!d) return;
  hooks.closeFind?.(); d.cands = null;
  try { processFind(d, await inv('mask_find_pii', { docId: d.id, kinds: ['rrn', 'phone', 'email', 'account', 'card', 'biz', 'license', 'passport'] }), '개인정보를'); } catch (e) { toast(errText(e)); }
}
export async function wordFind() {
  const d = D(); if (!d) return;
  const words = ($('#word')?.value || '').split(',').map(s => s.trim()).filter(Boolean);
  if (!words.length) { toast('가릴 단어를 입력해 주세요'); $('#word')?.focus(); return; }
  hooks.closeFind?.(); d.cands = null;
  try { processFind(d, await inv('mask_find_words', { docId: d.id, words }), '단어를'); } catch (e) { toast(errText(e)); }
}
export function candToggle(id) {
  const d = D(); if (!d?.cands) return; id = +id;
  d.cands.on.has(id) ? d.cands.on.delete(id) : d.cands.on.add(id);
  const c = d.cands.list.find(x => x.id === id), p = c && pageById(d, c.pageId);
  if (p) paintPage(d, p);
  hooks.renderInsp();
  const e = $(`#stage [data-cand]`); const el = c && V.boxes.get(c.pageId)?.querySelector('.cand'), st = $('#stage');
  if (el) { const a = el.getBoundingClientRect(), b = st.getBoundingClientRect(); if (a.top < b.top || a.bottom > b.bottom) st.scrollTop += a.top - b.top - b.height / 2; }
  void e;
}
export function candSet(all) { const d = D(); if (!d?.cands) return; d.cands.on = new Set(all ? d.cands.list.map(c => c.id) : []); hooks.render(); }
export async function candCancel() { const d = D(); if (!d) return; d.cands = null; inv('mask_clear_candidates', { docId: d.id }).catch(() => {}); hooks.render(); }
/** 켜 둔 후보를 가림상자로 바꾼다(저장 화면의 "가리고 저장"에서도 쓴다). 적용한 개수를 돌려준다 */
export async function applyCands(d, silent) {
  if (!d.cands) return 0;
  const ids = [...d.cands.on]; if (!ids.length) return 0;
  const r = await mutate(d, 'mask_apply', { candidateIds: ids, color: S.maskColor }, { quiet: true });
  d.cands = null; if (!r) return 0;
  hooks.render(); if (!silent) undoToast(`${num(ids.length)}곳을 가렸습니다`);
  return ids.length;
}
export async function clearPageMasks() {
  const d = D(), p = d && curPage(d); if (!p || !p.overlays.some(o => o.type === 'mask')) return;
  try { await inv('overlay_clear', { docId: d.id, pageId: p.id, onlyMasks: true }); } catch (e) { toast(errText(e)); return; }
  S.sel = null; await refresh(d); hooks.render(); undoToast('이 쪽의 가림을 지웠습니다');
}
export async function setMaskColor(c) {
  S.maskColor = c;
  const f = S.sel && findOverlay();
  if (f && f.o.type === 'mask') { try { await inv('overlay_update', { docId: f.d.id, pageId: f.p.id, overlay: { ...f.o, color: c } }); } catch (e) { toast(errText(e)); } await refresh(f.d); hooks.render(); } else hooks.renderInsp();
}
