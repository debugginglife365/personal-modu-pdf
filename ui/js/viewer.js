// 연속 스크롤 뷰어. 보이는 쪽(앞뒤 한 화면)만 그림을 요청하고, 나머지는 자리만 잡는다(수백 쪽도 가볍게).
import { $, $$, esc, clamp } from './util.js';
import { S, D, vis, curIndex, curPage, setCur, pageById, hooks, isPut } from './state.js';
import { inv, pageUrl, imageUrl } from './api.js';
import { viewSize, rectToView, K, isSide } from './geom.js';

export const V = { docId: null, tops: [], hts: [], pages: [], boxes: new Map(), root: null, jumpLock: 0, textCache: new Map(), imgBusy: 0, resTimer: null, scrollQueued: false };
const PAD_TOP = 20, GAP = 16, PAD_X = 24, MAX_LOAD = 3;
const safeColor = c => (/^#[0-9a-fA-F]{3,8}$/.test(c || '') ? c : '#000000');

export const pboxEl = id => V.boxes.get(id) || null;
export const pageEls = () => V.pages.map(p => V.boxes.get(p.id)).filter(Boolean);

/* ---------- 확대 맞춤 ---------- */
export function applyFit(d) {
  if (!d || !S.fit) return;
  const p = curPage(d); if (!p) return;
  const st = $('#stage'), w = st.clientWidth, h = st.clientHeight, b = viewSize(p, 1);
  S.zoom = S.fit === 'width' ? clamp((w - 64) / b.w, .25, S.fitMax || 1.6) : clamp(Math.min((w - 48) / b.w, (h - 40) / b.h), .15, 4);
}

/* ---------- 배치 ---------- */
export function renderViewer(d, keep) {
  const st = $('#stage');
  applyFit(d);
  const top = keep ? st.scrollTop : 0, left = keep ? st.scrollLeft : 0;
  V.docId = d.id; V.pages = vis(d); V.boxes = new Map();
  const root = document.createElement('div'); root.className = 'pages';
  let y = PAD_TOP, maxW = 0; V.tops = []; V.hts = [];
  const sizes = V.pages.map(p => viewSize(p, S.zoom));
  sizes.forEach(s => { maxW = Math.max(maxW, s.w); });
  const W = Math.max(st.clientWidth, maxW + PAD_X * 2);
  V.pages.forEach((p, i) => {
    const s = sizes[i], box = document.createElement('div');
    box.className = 'pbox'; box.dataset.page = p.id; box.dataset.idx = i;
    box.style.cssText = `left:${(W - s.w) / 2}px;top:${y}px;width:${s.w}px;height:${s.h}px;margin-left:0`;
    box.innerHTML = `<div class="ph">${i + 1}쪽</div>`;
    root.append(box); V.boxes.set(p.id, box); V.tops.push(y); V.hts.push(s.h); y += s.h + GAP;
  });
  root.style.cssText = `width:${W}px;height:${y - GAP + PAD_TOP}px`;
  st.replaceChildren(root); V.root = root;
  if (keep) { st.scrollTop = top; st.scrollLeft = left; } else gotoPage(curIndex(d), true);
  refreshActive();
}
/** 쪽 상자 위치는 left:50% 대신 px로 계산했으므로 margin 보정 없음 */
export function gotoPage(i, instant) {
  const d = D(); if (!d) return;
  const v = vis(d); i = clamp(i, 0, Math.max(0, v.length - 1));
  if (!v[i]) return;
  setCur(d, v[i].id);
  if (S.mode === 'organize' && instant !== 'stay') { hooks.setMode('viewer'); return; }
  if (V.tops[i] != null) { V.jumpLock = Date.now() + 150; $('#stage').scrollTop = V.tops[i] - 12; }
  syncCur(); refreshActive();
}
export function syncCur() {
  const d = D(); if (!d) return;
  const n = $('#pageno'), i = curIndex(d);
  if (n && document.activeElement !== n) n.value = i + 1;
  $$('#sidelist [data-idx]').forEach(e => e.classList.toggle('cur', +e.dataset.idx === i));
  const c = $('#sidelist .cur'), l = $('#sidelist');
  if (c && l) { const t = c.offsetTop, b = t + c.offsetHeight; if (t < l.scrollTop) l.scrollTop = t; else if (b > l.scrollTop + l.clientHeight) l.scrollTop = b - l.clientHeight; }
}
/** 스크롤하면 현재 쪽을 갱신하고, 보이는 쪽을 다시 계산 */
export function onScroll() {
  const d = D(); if (!d || S.mode === 'organize' || S.mode === 'tools') return;
  if (V.scrollQueued) return; V.scrollQueued = true;
  requestAnimationFrame(() => {
    V.scrollQueued = false;
    const dd = D(); if (!dd || V.docId !== dd.id) return;
    if (Date.now() >= V.jumpLock) {
      const st = $('#stage'), mid = st.scrollTop + st.clientHeight * .4;
      let i = 0; V.tops.forEach((t, k) => { if (t <= mid) i = k; });
      const p = V.pages[i];
      if (p && dd.curId !== p.id) { setCur(dd, p.id); syncCur(); }
    }
    refreshActive();
  });
}

/* ---------- 보이는 쪽 관리 ---------- */
export function activeRange() {
  const st = $('#stage'), h = st.clientHeight, t0 = st.scrollTop - h, t1 = st.scrollTop + h * 2;
  let a = -1, b = -1;
  for (let i = 0; i < V.tops.length; i++) { if (V.tops[i] + V.hts[i] >= t0 && V.tops[i] <= t1) { if (a < 0) a = i; b = i; } }
  return [a, b];
}
export function refreshActive() {
  const d = D(); if (!d || V.docId !== d.id || !V.root) return;
  const [a, b] = activeRange();
  V.pages.forEach((p, i) => {
    const box = V.boxes.get(p.id); if (!box) return;
    const on = i >= a && i <= b;
    if (on && !box.dataset.on) fillBox(d, p, box);
    else if (!on && box.dataset.on) clearBox(box);
  });
  pump();
}
function clearBox(box) { delete box.dataset.on; delete box.dataset.url; box.innerHTML = `<div class="ph">${+box.dataset.idx + 1}쪽</div>`; box.classList.remove('textmode'); }
function wantW(box) { return clamp(Math.round(box.offsetWidth * (window.devicePixelRatio || 1) / 128) * 128, 256, 4096); }
const pageKey = p => [p.src?.source ?? 'b', p.src?.page ?? '', p.rot, p.crop ? [p.crop.l, p.crop.t, p.crop.r, p.crop.b].join(',') : '', p.adjust ? [p.adjust.brightness, p.adjust.contrast, p.adjust.grayscale ? 1 : 0, p.adjust.threshold ? 1 : 0].join(',') : ''].join('|');
function fillBox(d, p, box) {
  box.dataset.on = '1';
  box.innerHTML = `<img class="pg" alt="" draggable="false" hidden><div class="ph">${+box.dataset.idx + 1}쪽</div><div class="tl"></div><div class="sf"></div><div class="ovl"></div>`;
  paintPage(d, p, box);
  wantImg(box);
  loadTextLayer(d, p, box);
  paintFind(p, box);
}
export function paintPage(d, p, box = V.boxes.get(p.id)) {
  if (!box) return;
  const o = box.querySelector('.ovl'); if (o) o.innerHTML = ovlHTML(d, p, box);
}
export function repaintAll() {
  const d = D(); if (!d) return;
  V.pages.forEach(p => { const b = V.boxes.get(p.id); if (b?.dataset.on) { paintPage(d, p, b); paintFind(p, b); } });
}

/* 그림 요청: 동시에 몇 장만(백엔드는 PDFium 하나를 순서대로 쓴다). 현재 화면 가운데에 가까운 쪽부터 */
function wantImg(box) { box.dataset.need = '1'; }
function pump() {
  const d = D(); if (!d) return;
  const st = $('#stage'), mid = st.scrollTop + st.clientHeight / 2;
  const need = [...V.boxes.values()].filter(b => b.dataset.on && b.dataset.need && !b.dataset.loading);
  need.sort((a, b) => Math.abs(a.offsetTop + a.offsetHeight / 2 - mid) - Math.abs(b.offsetTop + b.offsetHeight / 2 - mid));
  for (const box of need) {
    if (V.imgBusy >= MAX_LOAD) break;
    const p = pageById(d, +box.dataset.page); if (!p) continue;
    const url = pageUrl(d.id, p.id, { w: wantW(box), fmt: 'jpg', q: 88, v: pageKey(p) });
    if (box.dataset.url === url) { delete box.dataset.need; continue; }
    box.dataset.loading = '1'; V.imgBusy++;
    const im = new Image();
    const done = ok => {
      V.imgBusy--; delete box.dataset.loading;
      if (!box.isConnected || !box.dataset.on) { pump(); return; }
      delete box.dataset.need;
      const pg = box.querySelector('img.pg');
      if (ok && pg) { pg.src = url; pg.hidden = false; box.dataset.url = url; box.querySelector('.ph')?.remove(); box.querySelector('.perr')?.remove(); }
      else if (!ok) { box.querySelector('.ph')?.remove(); if (!box.querySelector('.perr')) box.insertAdjacentHTML('beforeend', '<div class="perr">쪽을 그리지 못했습니다</div>'); }
      pump();
    };
    im.onload = () => done(true); im.onerror = () => done(false); im.src = url;
  }
}
/** 확대·축소 뒤 해상도 갱신(깜박이지 않게 새 그림을 다 받은 뒤 바꾼다) */
export function scheduleResolution() {
  clearTimeout(V.resTimer);
  V.resTimer = setTimeout(() => { V.boxes.forEach(b => { if (b.dataset.on) b.dataset.need = '1'; }); pump(); }, 180);
}
export function resizeBoxes(d) {
  /* 확대·축소: 구조는 그대로 두고 크기만 다시 계산 */
  const st = $('#stage');
  const sizes = V.pages.map(p => viewSize(p, S.zoom));
  const maxW = Math.max(0, ...sizes.map(s => s.w)), W = Math.max(st.clientWidth, maxW + PAD_X * 2);
  let y = PAD_TOP; V.tops = []; V.hts = [];
  V.pages.forEach((p, i) => {
    const s = sizes[i], box = V.boxes.get(p.id);
    box.style.left = (W - s.w) / 2 + 'px'; box.style.top = y + 'px'; box.style.width = s.w + 'px'; box.style.height = s.h + 'px';
    V.tops.push(y); V.hts.push(s.h); y += s.h + GAP;
  });
  V.root.style.width = W + 'px'; V.root.style.height = y - GAP + PAD_TOP + 'px';
  V.boxes.forEach((b, id) => { if (b.dataset.on) { const p = pageById(d, id); paintPage(d, p, b); paintFind(p, b); relayoutText(b, p); } });
  scheduleResolution();
  refreshActive();
}

/* ---------- 오버레이 그리기 ---------- */
export function objRect(p, o, box) {
  const W = box.offsetWidth, H = box.offsetHeight, r = rectToView(p, o.rect);
  return { l: r.x * W, t: r.y * H, w: r.w * W, h: r.h * H };
}
function inner(p, o, W, H, content) {
  /* 쪽이 돌아가 있으면 안쪽 내용도 같이 돌린다(안쪽은 회전 전 크기) */
  const iw = o.rect.w * p.wPt * K * S.zoom, ih = o.rect.h * p.hPt * K * S.zoom;
  return `<div class="oin" style="width:${iw}px;height:${ih}px;transform:translate(-50%,-50%) rotate(${p.rot}deg)">${content}</div>`;
}
export function ovlHTML(d, p, box) {
  const W = box.offsetWidth, H = box.offsetHeight, edit = S.mode === 'mask' || isPut();
  let h = '';
  const selId = S.sel && S.sel.docId === d.id && S.sel.pageId === p.id ? S.sel.id : null;
  for (const o of p.overlays) {
    const r = rectToView(p, o.rect), st = `left:${r.x * W}px;top:${r.y * H}px;width:${r.w * W}px;height:${r.h * H}px`;
    const sel = edit && selId === o.id;
    const mine = (S.mode === 'mask' && o.type === 'mask') || (isPut() && o.type !== 'mask');
    const cls = `obj ${sel ? 'sel' : ''}`;
    if (o.type === 'mask') {
      const mos = o.color === 'mosaic', light = !mos && /^#(fff|ffffff)$/i.test(o.color);
      h += `<div class="${cls} mask ${mos ? 'mosaic' : ''} ${light ? 'light' : ''}" data-obj="${o.id}" style="${st};${mos ? '' : `background:${safeColor(o.color)}`}">${sel && mine ? handles(p, o) : ''}</div>`;
    } else if (o.type === 'image') {
      h += `<div class="${cls}" data-obj="${o.id}" style="${st}">${inner(p, o, W, H, `<img src="${imageUrl(o.imageId)}" alt="" draggable="false" style="opacity:${o.opacity ?? 1}">`)}${sel && mine ? handles(p, o) : ''}</div>`;
    } else if (o.type === 'text') {
      const fs = o.fontSizePt * K * S.zoom;
      h += `<div class="${cls}" data-obj="${o.id}" style="${st}">${inner(p, o, W, H, `<div class="otext" style="font-size:${fs}px;color:${safeColor(o.color)};font-weight:${o.bold ? 700 : 400};text-align:${o.align || 'left'}">${esc(o.text)}</div>`)}${sel && mine ? handles(p, o) : ''}</div>`;
    } else if (o.type === 'check') {
      h += `<div class="${cls}" data-obj="${o.id}" style="${st}">${inner(p, o, W, H, `<svg class="ochk" viewBox="0 0 100 100" preserveAspectRatio="none"><polyline points="14,55 40,84 86,18" fill="none" stroke="${safeColor(o.color)}" stroke-width="9" stroke-linecap="round" stroke-linejoin="round" vector-effect="non-scaling-stroke" style="stroke-width:${Math.max(2, Math.min(r.w * W, r.h * H) * .09)}px"/></svg>`)}${sel && mine ? handles(p, o) : ''}</div>`;
    } else if (o.type === 'highlight') {
      h += `<div class="${cls}" data-obj="${o.id}" style="${st}"><div class="ohl" style="background:${safeColor(o.color)};opacity:${o.opacity ?? .4}"></div>${sel && mine ? handles(p, o) : ''}</div>`;
    }
  }
  if (S.mode === 'mask' && d.cands) {
    for (const c of d.cands.list.filter(c => c.pageId === p.id)) for (const rc of c.rects) {
      const r = rectToView(p, rc);
      h += `<div class="cand ${d.cands.on.has(c.id) ? '' : 'off'}" data-cand="${c.id}" style="left:${r.x * W}px;top:${r.y * H}px;width:${r.w * W}px;height:${r.h * H}px"></div>`;
    }
  }
  if (S.mode === 'viewer') h += pendingFx(d, p, W, H);
  return h;
}
/* 저장할 때 넣기로 한 워터마크·쪽 번호의 모습(미리보기) */
function pendingFx(d, p, W, H) {
  let h = '';
  if (d.pend.wm) h += `<div class="pwm" style="font-size:${d.pend.wm.fontSizePt * K * S.zoom}px;transform:rotate(${-d.pend.wm.angleDeg}deg);color:${safeColor(d.pend.wm.color)};opacity:${d.pend.wm.opacity}">${esc(d.pend.wm.text)}</div>`;
  if (d.pend.pnum) {
    const i = vis(d).indexOf(p), n = d.pend.pnum, t = n.format.replace('{n}', i + n.startAt).replace('{total}', vis(d).length);
    const pos = n.position, vert = pos.startsWith('top') ? 'top:10px' : 'bottom:10px', al = pos.endsWith('left') ? 'left' : pos.endsWith('right') ? 'right' : 'center';
    h += `<div class="pnum" style="${vert};text-align:${al};padding:0 24px;font-size:${n.fontSizePt * K * S.zoom}px;color:${safeColor(n.color)}">${esc(t)}</div>`;
  }
  return h;
}
const HANG = { n: 0, ne: 45, e: 90, se: 135, s: 180, sw: 225, w: 270, nw: 315 };
const cursorFor = (h, rot) => ['ns', 'nesw', 'ew', 'nwse'][(((HANG[h] + rot) % 180) + 180) % 180 / 45] + '-resize';
export function handleKinds(o) { return isPut() && o.type !== 'highlight' ? ['se', 'nw', 'ne', 'sw'] : ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']; }
function handles(p, o) {
  const pos = { nw: [0, 0], n: [50, 0], ne: [100, 0], e: [100, 50], se: [100, 100], s: [50, 100], sw: [0, 100], w: [0, 50] };
  return handleKinds(o).map(h => `<i class="h" data-h="${h}" style="left:${pos[h][0]}%;top:${pos[h][1]}%;cursor:${cursorFor(h, p.rot)}"></i>`).join('');
}

/* ---------- 글자 선택층 ---------- */
export async function pageText(d, p) {
  const key = d.id + ':' + p.id + ':' + (p.src?.source ?? 'b');   // 바로잡기처럼 쪽 원본이 바뀌면 다시 읽는다
  if (!V.textCache.has(key)) V.textCache.set(key, inv('page_text', { docId: d.id, pageId: p.id }).catch(() => ({ hasTextLayer: false, text: '', words: [] })));
  return V.textCache.get(key);
}
export function clearTextCache(docId) { for (const k of [...V.textCache.keys()]) if (docId == null || k.startsWith(docId + ':')) V.textCache.delete(k); }
async function loadTextLayer(d, p, box) {
  const textmode = S.mode === 'viewer' && S.tool === 'select';
  box.classList.toggle('textmode', textmode);
  if (!textmode) return;
  const t = await pageText(d, p);
  if (!box.isConnected || !box.dataset.on || !t.hasTextLayer) return;
  box._words = t.words; relayoutText(box, p);
}
export function relayoutText(box, p) {
  const tl = box.querySelector('.tl'); if (!tl || !box._words) return;
  const d = D(); if (!d) return;
  const W = box.offsetWidth, H = box.offsetHeight;
  const masks = p.overlays.filter(o => o.type === 'mask').map(o => o.rect);
  /* 가림상자 아래의 글자는 선택·복사할 수 없게 뺀다 */
  const hit = r => masks.some(m => r.x < m.x + m.w && m.x < r.x + r.w && r.y < m.y + m.h && m.y < r.y + r.h);
  let h = '';
  for (const w of box._words) {
    if (hit(w.rect)) continue;
    const r = rectToView(p, w.rect);
    h += `<span style="left:${r.x * W}px;top:${r.y * H}px;width:${r.w * W}px;height:${r.h * H}px;font-size:${Math.max(4, Math.min(r.w * W, r.h * H) * .9)}px">${esc(w.t)} </span>`;
  }
  tl.innerHTML = h;
}

/* ---------- 검색 표시 ---------- */
export function paintFind(p, box) {
  const sf = box.querySelector('.sf'); if (!sf) return;
  const f = S.find;
  if (!f || !f.flat.length) { sf.innerHTML = ''; return; }
  const W = box.offsetWidth, H = box.offsetHeight;
  sf.innerHTML = f.flat.map((h, i) => h.pageId === p.id ? { h, i } : null).filter(Boolean).map(({ h, i }) => {
    const r = rectToView(p, h.rect);
    return `<mark class="hit ${i === f.i ? 'on' : ''}" style="left:${r.x * W}px;top:${r.y * H}px;width:${r.w * W}px;height:${r.h * H}px"></mark>`;
  }).join('');
}
export function repaintFind() { const d = D(); if (!d) return; V.pages.forEach(p => { const b = V.boxes.get(p.id); if (b?.dataset.on) paintFind(p, b); }); }
export function scrollToHit() {
  const f = S.find, d = D(); if (!f || !d || !f.flat[f.i]) return;
  const h = f.flat[f.i], i = V.pages.findIndex(p => p.id === h.pageId); if (i < 0) return;
  const p = V.pages[i], r = rectToView(p, h.rect), st = $('#stage');
  const y = V.tops[i] + (r.y + r.h / 2) * V.hts[i];
  V.jumpLock = Date.now() + 200;
  st.scrollTop = y - st.clientHeight / 2; setCur(d, p.id); syncCur(); refreshActive();
}

/* ---------- 눈에 보이는 가운데 ---------- */
export function visibleSpot(d) {
  const st = $('#stage'), r = st.getBoundingClientRect();
  let best = null, area = 0;
  V.pages.forEach(p => {
    const el = V.boxes.get(p.id); if (!el) return;
    const q = el.getBoundingClientRect(), l = Math.max(q.left, r.left), R = Math.min(q.right, r.right), t = Math.max(q.top, r.top), b = Math.min(q.bottom, r.bottom);
    const a = Math.max(0, R - l) * Math.max(0, b - t);
    if (a > area) { area = a; best = { p, el, cx: (l + R) / 2, cy: (t + b) / 2 }; }
  });
  if (!best) { const p = curPage(d); return { p, u: .5, v: .5 }; }
  const q = best.el.getBoundingClientRect();
  return { p: best.p, u: (best.cx - q.left) / q.width, v: (best.cy - q.top) / q.height };
}
export function getView() {
  const st = $('#stage'), r = st.getBoundingClientRect(), cy = r.top + r.height / 2, els = pageEls();
  if (!els.length) return null;
  let i = els.findIndex(e => e.getBoundingClientRect().bottom >= cy); if (i < 0) i = els.length - 1;
  const q = els[i].getBoundingClientRect();
  return { i, f: (cy - q.top) / q.height, top: st.scrollTop < 4 };
}
export function setView(v) {
  const st = $('#stage'); if (!v) return;
  if (v.top) { st.scrollTop = 0; refreshActive(); return; }
  const y = V.tops[v.i]; if (y == null) return;
  V.jumpLock = Date.now() + 150;
  st.scrollTop = y + V.hts[v.i] * v.f - st.clientHeight / 2; refreshActive();
}
/* 쪽 이동 중 선택한 쪽 하나만 다시 그림 */
export function toViewFrac(e, box) { const r = box.getBoundingClientRect(); return [(e.clientX - r.left) / r.width, (e.clientY - r.top) / r.height]; }
