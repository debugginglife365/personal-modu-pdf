// 왼쪽 패널: 썸네일 / 목차
import { $, esc } from './util.js';
import { S, D, vis, curIndex } from './state.js';
import { inv } from './api.js';
import { thumbHTML, lazyThumbs } from './thumbs.js';
import { syncCur } from './viewer.js';
import { track } from './gesture.js';
import { movePages } from './docs.js';
import { setSel, range } from './organize.js';

const toc = { key: '', items: null };
export function renderSide() {
  const d = D(), s = $('#side');
  const show = d && S.side && S.mode !== 'organize' && S.mode !== 'tools';
  s.style.display = show ? '' : 'none';
  s.onpointerdown = sideDown;   // 썸네일을 끌어 순서 바꾸기
  if (!show) { s.innerHTML = ''; return; }
  const top = $('#sidelist')?.scrollTop || 0, w = matchMedia('(max-width:1180px)').matches ? 92 : 112, v = vis(d), cur = curIndex(d);
  let list;
  if (S.sideTab === 'thumb') list = v.map((p, i) => `<div class="sthumb ${i === cur ? 'cur' : ''} ${d.sel.has(p.id) ? 'sel' : ''}" data-goto="${i}" data-idx="${i}" data-id="${p.id}" aria-pressed="${d.sel.has(p.id)}" role="button" aria-label="${i + 1}쪽으로 이동">${thumbHTML(d, p, w, w * 1.414)}<span class="sub">${i + 1}</span></div>`).join('');
  else list = outlineHTML(d, v, cur);
  s.innerHTML = `<div class="seg" role="tablist">${[['thumb', '썸네일'], ['outline', '목차']].map(x => `<button role="tab" aria-selected="${S.sideTab === x[0]}" class="${S.sideTab === x[0] ? 'on' : ''}" data-act="sideTab" data-arg="${x[0]}">${x[1]}</button>`).join('')}</div><div id="sidelist">${list}</div>`;
  const sl = $('#sidelist'); sl.scrollTop = top;
  if (S.sideTab === 'thumb') lazyThumbs(sl, sl); else ensureToc(d);
}
function outlineHTML(d, v, cur) {
  const key = d.id + ':' + d.st.rev;
  if (toc.key === key && toc.items) {
    if (!toc.items.length) return '<p class="sub" style="padding:8px">이 문서에는 목차가 없습니다.</p>';
    const out = [], walk = (items, lv) => items.forEach(it => { const i = it.pageId == null ? -1 : v.findIndex(p => p.id === it.pageId); out.push(`<div class="ol lv${Math.min(lv, 3)} ${i === cur && i >= 0 ? 'cur' : ''}" ${i >= 0 ? `data-goto="${i}"` : ''} data-idx="${i}"><span>${esc(it.title || '(제목 없음)')}</span><span class="sub">${i >= 0 ? i + 1 : ''}</span></div>`); walk(it.children || [], lv + 1); });
    walk(toc.items, 0); return out.join('');
  }
  return `<p class="sub" style="padding:8px">목차를 읽는 중…</p>`;
}
async function ensureToc(d) {
  const key = d.id + ':' + d.st.rev; if (toc.key === key) return;
  toc.key = key; toc.items = null;
  try { toc.items = await inv('get_toc', { docId: d.id }); } catch { toc.items = []; }
  if (D() === d && S.sideTab === 'outline') { const sl = $('#sidelist'); if (sl) { const top = sl.scrollTop; sl.innerHTML = outlineHTML(d, vis(d), curIndex(d)); sl.scrollTop = top; syncCur(); } }
}

// ---- 썸네일 선택(클릭·Ctrl·Shift, 페이지 정리와 같은 선택)과 끌어 순서 바꾸기. 선택한 쪽을 함께 옮기고, 놓으면 실행 취소 알림이 뜬다.
let insEl = null;
function insAt(l) {
  if (!l) { insEl?.remove(); insEl = null; return; }
  if (!insEl) { insEl = document.createElement('div'); insEl.className = 'insline'; document.body.append(insEl); }
  Object.assign(insEl.style, { left: l.left + 'px', top: l.top + 'px', width: l.width + 'px', height: '4px' });
}
function sideDown(e) {
  if (e.button !== 0 || S.sideTab !== 'thumb') return;
  const el = e.target.closest('.sthumb'), d = D(), list = $('#sidelist'); if (!d || !list) return;
  if (!el) { if (e.target === list && e.clientX < list.getBoundingClientRect().left + list.clientWidth) setSel([]); return; }   // 빈 곳: 선택 해제
  const from = +el.dataset.idx, page = vis(d)[from]; if (!page) return;
  getSelection()?.removeAllRanges();   // 남아 있는 글자 선택 때문에 Ctrl+C가 글자를 복사하지 않게
  const multi = e.ctrlKey || e.metaKey;
  // 아직 고른 쪽이 없으면 지금 보는 쪽을 기준으로 삼는다
  if ((multi || e.shiftKey) && !d.sel.size) { const c = vis(d)[curIndex(d)]; d.sel = new Set([c.id]); d.anchor = c.id; }
  if (e.shiftKey) { const r = range(d.anchor ?? page.id, page.id); setSel(multi ? [...d.sel, ...r] : r, page.id); return; }
  if (multi) { const n = new Set(d.sel); n.has(page.id) ? n.delete(page.id) : n.add(page.id); d.anchor = page.id; setSel(n, page.id); return; }
  const deferred = d.sel.has(page.id);
  if (!deferred) { d.anchor = page.id; setSel([page.id], page.id); }
  const x0 = e.clientX, y0 = e.clientY;
  let dragging = false, ghost = null, target = null, ly = y0, lx = x0, timer = null;
  const update = () => {
    const ts = [...list.querySelectorAll('.sthumb')]; if (!ts.length) return;
    let at = ts.length;
    for (let i = 0; i < ts.length; i++) { const r = ts[i].getBoundingClientRect(); if (ly < r.top + r.height / 2) { at = i; break; } }
    const ref = (at < ts.length ? ts[at] : ts[ts.length - 1]).getBoundingClientRect(), lr = list.getBoundingClientRect();
    target = at;
    insAt({ left: ref.left, width: ref.width, top: Math.min(Math.max(at < ts.length ? ref.top - 2 : ref.bottom + 1, lr.top), lr.bottom - 4) });
    ghost.style.left = lx + 14 + 'px'; ghost.style.top = ly + 12 + 'px';
  };
  const clean = () => { ghost?.remove(); insAt(null); clearInterval(timer); };
  track(ev => {
    lx = ev.clientX; ly = ev.clientY;
    if (!dragging) {
      if (Math.hypot(lx - x0, ly - y0) < 6) return;
      dragging = true; ghost = document.createElement('div'); ghost.className = 'ghost-drag'; ghost.textContent = `${d.sel.size > 1 ? d.sel.size + '쪽' : from + 1 + '쪽'} 옮기는 중 (Esc 취소)`; document.body.append(ghost);
      timer = setInterval(() => { const r = list.getBoundingClientRect(), v = ly < r.top + 40 ? -12 : ly > r.bottom - 40 ? 12 : 0; if (v) { list.scrollTop += v; update(); } }, 30);
    }
    update();
  }, () => {
    const tg = target; clean();
    if (!dragging) { if (deferred) { d.anchor = page.id; setSel([page.id], page.id); } return; }
    // 끌기가 끝나면 브라우저가 클릭을 하나 더 만들어 그 쪽으로 이동해 버리므로 한 번만 막는다
    const stop = ev => { ev.stopPropagation(); ev.preventDefault(); };
    addEventListener('click', stop, { capture: true, once: true }); setTimeout(() => removeEventListener('click', stop, { capture: true }), 60);
    if (tg != null) movePages(vis(d).filter(p => d.sel.has(p.id)).map(p => p.id), tg);
  }, clean);
}
