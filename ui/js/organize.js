// 페이지 정리: 카드 격자, 선택, 끌어서 순서 변경, 사각형 선택
import { $, $$, clamp } from './util.js';
import { S, D, hooks, vis } from './state.js';
import { thumbHTML, lazyThumbs } from './thumbs.js';
import { track } from './gesture.js';
import { movePages } from './docs.js';

export function renderOrganize(d) {
  const st = $('#stage'), t = S.thumb;
  st.innerHTML = `<div class="grid" id="grid">${vis(d).map((p, i) => `<div class="card ${d.sel.has(p.id) ? 'sel' : ''} ${d.focus === p.id ? 'focus' : ''}" data-card="${p.id}" data-idx="${i}" style="width:${t + 22}px" role="button" aria-label="${i + 1}쪽"><div class="holder" style="width:${t}px;height:${t * 1.414}px">${thumbHTML(d, p, t, t * 1.414)}</div><span class="num">${i + 1}쪽</span></div>`).join('')}</div>`;
  lazyThumbs(st, st);
}
export function setSel(ids, focus) { const d = D(); d.sel = new Set(ids); if (focus !== undefined) d.focus = focus; paintSel(); }
export function paintSel() {
  const d = D();
  $$('.card').forEach(c => { const i = +c.dataset.card; c.classList.toggle('sel', d.sel.has(i)); c.classList.toggle('focus', d.focus === i); c.setAttribute('aria-pressed', d.sel.has(i)); });
  $$('.sthumb').forEach(c => { const on = d.sel.has(+c.dataset.id); c.classList.toggle('sel', on); c.setAttribute('aria-pressed', on); });
  hooks.renderPanels();
}
export const range = (a, b) => { const v = vis(D()), i = v.findIndex(p => p.id === a), j = v.findIndex(p => p.id === b); return v.slice(Math.min(i, j), Math.max(i, j) + 1).map(p => p.id); };

/** 가장 가까운 항목과 끼울 위치(앞/뒤). horiz=격자(가로 우선), 아니면 세로 목록 */
export function nearest(items, x, y, horiz) {
  let best = 0, bd = 1e18, after = false, rect;
  items.forEach((it, i) => {
    const r = it.getBoundingClientRect(), cx = r.left + r.width / 2, cy = r.top + r.height / 2;
    const dist = horiz ? (Math.max(r.top - y, 0, y - r.bottom) * 1000 + Math.abs(x - cx)) : Math.abs(y - cy);
    if (dist < bd) { bd = dist; best = i; rect = r; after = horiz ? x > cx : y > cy; }
  });
  const line = horiz ? { left: after ? rect.right + 3 : rect.left - 6, top: rect.top, width: 4, height: rect.height } : { left: rect.left, top: after ? rect.bottom + 6 : rect.top - 9, width: rect.width, height: 4 };
  return { at: best + (after ? 1 : 0), line };
}
let insEl = null;
export function insLine(l) {
  if (!l) { insEl?.remove(); insEl = null; return; }
  if (!insEl) { insEl = document.createElement('div'); insEl.className = 'insline'; document.body.append(insEl); }
  const st = $('#stagewrap').getBoundingClientRect(), top = clamp(l.top, st.top, st.bottom - 8), h = Math.max(4, Math.min(l.top + l.height, st.bottom) - top);
  Object.assign(insEl.style, { left: l.left + 'px', top: top + 'px', width: l.width + 'px', height: h + 'px' });
}

export function organizeDown(e) {
  const d = D(), st = $('#stage'), card = e.target.closest('.card'), x0 = e.clientX, y0 = e.clientY;
  if (card) {
    const id = +card.dataset.card; let deferred = false;
    if (e.shiftKey && d.anchor != null) setSel(e.ctrlKey || e.metaKey ? [...d.sel, ...range(d.anchor, id)] : range(d.anchor, id), id);
    else if (e.ctrlKey || e.metaKey) { d.sel.has(id) ? d.sel.delete(id) : d.sel.add(id); d.anchor = id; d.focus = id; paintSel(); return; }
    else if (d.sel.has(id)) deferred = true;
    else { d.anchor = id; setSel([id], id); }
    let dragging = false, ghost = null, target = null, lx = x0, ly = y0, timer = null;
    const update = () => {
      const r = st.getBoundingClientRect(), inside = lx >= r.left && lx <= r.right && ly >= r.top && ly <= r.bottom;
      if (inside) { const n = nearest($$('.card'), lx, ly, true); target = n.at; insLine(n.line); } else { target = null; insLine(null); }
      ghost.style.left = lx + 14 + 'px'; ghost.style.top = ly + 12 + 'px';
    };
    const clean = () => { ghost?.remove(); insLine(null); clearInterval(timer); $$('.card.moving').forEach(c => c.classList.remove('moving')); };
    track(ev => {
      lx = ev.clientX; ly = ev.clientY;
      if (!dragging) {
        if (Math.hypot(lx - x0, ly - y0) < 6) return;
        dragging = true; ghost = document.createElement('div'); ghost.className = 'ghost-drag'; ghost.textContent = `${d.sel.size}쪽 옮기는 중 (Esc 취소)`; document.body.append(ghost);
        $$('.card').forEach(c => c.classList.toggle('moving', d.sel.has(+c.dataset.card)));
        timer = setInterval(() => { const r = st.getBoundingClientRect(), v = ly < r.top + 50 ? -14 : ly > r.bottom - 50 ? 14 : 0; if (v) { st.scrollTop += v; update(); } }, 30);
      }
      update();
    }, () => { const tg = target; clean(); if (dragging) { if (tg != null) movePages(vis(d).filter(p => d.sel.has(p.id)).map(p => p.id), tg); } else if (deferred) { d.anchor = id; setSel([id], id); } }, clean);
    return;
  }
  /* 빈 곳: 사각형 선택 */
  const r = st.getBoundingClientRect(); if (e.clientX > r.left + st.clientWidth) return;
  const base = (e.ctrlKey || e.metaKey || e.shiftKey) ? new Set(d.sel) : new Set(), sx = x0 - r.left + st.scrollLeft, sy = y0 - r.top + st.scrollTop; let m = null;
  setSel([...base]);
  track(ev => {
    if (ev.clientY > r.bottom - 30) st.scrollTop += 14; if (ev.clientY < r.top + 30) st.scrollTop -= 14;
    const cx = clamp(ev.clientX - r.left, 0, st.clientWidth) + st.scrollLeft, cy = clamp(ev.clientY - r.top, 0, st.clientHeight) + st.scrollTop;
    if (!m) { if (Math.hypot(cx - sx, cy - sy) < 4) return; m = document.createElement('div'); m.className = 'marquee'; st.append(m); }
    const L = Math.min(sx, cx), T = Math.min(sy, cy), W = Math.abs(cx - sx), H = Math.abs(cy - sy);
    Object.assign(m.style, { left: L + 'px', top: T + 'px', width: W + 'px', height: H + 'px' });
    const sel = new Set(base);
    $$('.card').forEach(c => { const q = c.getBoundingClientRect(), a = q.left - r.left + st.scrollLeft, b = q.top - r.top + st.scrollTop; if (a < L + W && a + q.width > L && b < T + H && b + q.height > T) sel.add(+c.dataset.card); });
    d.sel = sel; $$('.card').forEach(c => c.classList.toggle('sel', sel.has(+c.dataset.card)));
  }, () => { m?.remove(); paintSel(); }, () => { m?.remove(); setSel([...base]); });
}

export function arrowOrganize(e) {
  const d = D(), v = vis(d); if (!v.length) return;
  const cards = $$('.card'), cols = cards.filter(c => c.offsetTop === cards[0].offsetTop).length || 1;
  const i = v.findIndex(p => p.id === d.focus), step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -cols, ArrowDown: cols, Home: -1e9, End: 1e9 }[e.key];
  const j = i < 0 ? 0 : clamp(i + step, 0, v.length - 1), id = v[j].id;
  if (e.altKey) {
    if (i < 0) return;
    const sel = d.sel.size ? [...d.sel] : [d.focus], idx = v.map((p, k) => (sel.includes(p.id) ? k : -1)).filter(k => k >= 0);
    movePages(sel, step < 0 ? Math.max(0, idx[0] + step) : Math.min(v.length, idx.at(-1) + 1 + step)); return;
  }
  if (e.shiftKey) { if (d.anchor == null) d.anchor = d.focus ?? id; setSel(range(d.anchor, id), id); }
  else if (e.ctrlKey) { d.focus = id; paintSel(); }
  else { d.anchor = id; setSel([id], id); }
  $(`.card[data-card="${id}"]`)?.scrollIntoView({ block: 'nearest' });
}
export function toggleFocus() {
  const d = D(); if (d.focus != null) { d.sel.has(d.focus) ? d.sel.delete(d.focus) : d.sel.add(d.focus); paintSel(); }
}
