// 가림상자·서명·글자 등 쪽 위 오브젝트: 만들기·선택·이동·크기·지우기·반복·글자 고치기
import { $, $$, clamp, esc, todayText } from './util.js';
import { S, D, hooks, vis, pageById, findOverlay, setCur, isPut } from './state.js';
import { inv, errText } from './api.js';
import { toast, undoToast, openDlg, closeDlg } from './kit.js';
import { track } from './gesture.js';
import { pboxEl, paintPage, visibleSpot, toViewFrac, handleKinds } from './viewer.js';
import { rectToView, rectFromView, viewToBase, viewDeltaToBase } from './geom.js';
import { refresh } from './docs.js';

let lastDown = {};
export function selectObj(sel) {
  const prev = S.sel; S.sel = sel || null;
  const d = D(); if (!d) return;
  [prev, S.sel].forEach(s => { if (s) { const p = pageById(d, s.pageId); if (p) paintPage(d, p); } });
  hooks.renderPanels();
}
const usable = (type) => (S.mode === 'mask' ? type === 'mask' : type !== 'mask');

/* ---------- 오버레이 저장 ---------- */
async function commit(d, p, o) {
  try { await inv('overlay_update', { docId: d.id, pageId: p.id, overlay: o }); } catch (e) { toast(errText(e)); }
  await refresh(d); const np = pageById(d, p.id); if (np) paintPage(d, np); hooks.renderPanels();
}
export async function addOverlay(d, p, ov, o = {}) {
  let r;
  try { r = await inv('overlay_add', { docId: d.id, pageId: p.id, overlay: { ...ov, id: 0 } }); } catch (e) { toast(errText(e)); return null; }
  await refresh(d);
  if (o.select !== false) S.sel = { docId: d.id, pageId: p.id, id: r.id };
  const np = pageById(d, p.id); if (np) paintPage(d, np);
  hooks.renderPanels(); return r;
}

/* ---------- 포인터 ---------- */
export function editDown(e) {
  const d = D(), box = e.target.closest('.pbox'); if (!d) return;
  if (!box) { selectObj(null); cancelPlace(); return; }
  const p = pageById(d, +box.dataset.page); if (!p) return;
  if (d.curId !== p.id) { setCur(d, p.id); hooks.syncCur(); }
  const cand = e.target.closest('.cand');
  if (cand) { hooks.candToggle(+cand.dataset.cand); return; }
  const objEl = e.target.closest('.obj'), h = e.target.closest('.h');
  const [u0, v0] = toViewFrac(e, box);
  e.preventDefault(); $('#stage').focus({ preventScroll: true });
  if (placing && !h) { const pl = placing; cancelPlace(); placeOverlay(d, p, u0, v0, pl.build); return; }
  const ov = objEl ? p.overlays.find(o => o.id === +objEl.dataset.obj) : null;
  if (ov && usable(ov.type)) {
    if (!h && isPut() && lastDown.id === ov.id && e.timeStamp - lastDown.t < 450 && ov.type === 'text') { lastDown = {}; dlgEditText({ docId: d.id, pageId: p.id, id: ov.id }); return; }
    lastDown = { id: ov.id, t: e.timeStamp };
    selectObj({ docId: d.id, pageId: p.id, id: ov.id });
    const start = { ...ov.rect }, startFont = ov.fontSizePt, dir = h?.dataset.h;
    const W = box.offsetWidth, H = box.offsetHeight, rv0 = rectToView(p, start);
    let moved = false;
    const cur = () => pageById(d, p.id)?.overlays.find(o => o.id === ov.id);
    const cancel = () => { const c = cur(); if (c) { c.rect = { ...start }; if (startFont != null) c.fontSizePt = startFont; paintPage(d, pageById(d, p.id)); } };
    track(ev => {
      const [u, v] = toViewFrac(ev, box), du = u - u0, dv = v - v0; const c = cur(); if (!c) return;
      if (!moved) { if (Math.abs(du * W) + Math.abs(dv * H) < 4) return; moved = true; }
      let r;
      if (!dir) r = { x: clamp(rv0.x + du, 0, 1 - rv0.w), y: clamp(rv0.y + dv, 0, 1 - rv0.h), w: rv0.w, h: rv0.h };
      else {
        let l = rv0.x, t = rv0.y, rt = rv0.x + rv0.w, b = rv0.y + rv0.h;
        const mw = 6 / W, mh = 6 / H;
        if (dir.includes('w')) l = clamp(rv0.x + du, 0, rt - mw); if (dir.includes('e')) rt = clamp(rt + du, l + mw, 1);
        if (dir.includes('n')) t = clamp(rv0.y + dv, 0, b - mh); if (dir.includes('s')) b = clamp(b + dv, t + mh, 1);
        if (handleKinds(c).length === 4) {
          const asp = (rv0.w * W) / (rv0.h * H); let hh = ((rt - l) * W) / asp / H;
          if (t + hh > 1 && !dir.includes('n')) { hh = 1 - t; const ww = hh * H * asp / W; if (dir.includes('w')) l = rt - ww; else rt = l + ww; }
          if (dir.includes('n')) { t = b - hh; if (t < 0) { t = 0; hh = b; const ww = hh * H * asp / W; if (dir.includes('w')) l = rt - ww; else rt = l + ww; } } else b = t + hh;
        }
        r = { x: l, y: t, w: rt - l, h: b - t };
      }
      c.rect = rectFromView(p, r);
      if (c.type === 'text' && dir) c.fontSizePt = Math.max(2, (startFont || 12) * (r.w / rv0.w));
      paintPage(d, pageById(d, p.id));
    }, async () => { if (moved) { const c = cur(); if (c) await commit(d, pageById(d, p.id), c); } }, cancel);
    return;
  }
  selectObj(null);
  if (S.mode !== 'mask' || d.cands) return;
  /* 빈 곳에서 끌어 가림상자 만들기 */
  const tmp = document.createElement('div'); tmp.className = 'temp-mask'; box.querySelector('.ovl').append(tmp);
  const W = box.offsetWidth, H = box.offsetHeight; let rv = null;
  const cancel = () => tmp.remove();
  track(ev => {
    let [u, v] = toViewFrac(ev, box); u = clamp(u, 0, 1); v = clamp(v, 0, 1);
    rv = { x: Math.min(u, u0), y: Math.min(v, v0), w: Math.abs(u - u0), h: Math.abs(v - v0) };
    Object.assign(tmp.style, { left: rv.x * W + 'px', top: rv.y * H + 'px', width: rv.w * W + 'px', height: rv.h * H + 'px' });
  }, async () => {
    tmp.remove();
    if (rv && rv.w * W > 6 && rv.h * H > 4) await addOverlay(d, p, { type: 'mask', rect: rectFromView(p, rv), color: S.maskColor, origin: 'manual' });
  }, cancel);
}

/* ---------- 지우기·복제·반복·이동(방향키) ---------- */
export async function delObj() {
  const f = findOverlay(); if (!f) return;
  const isMask = f.o.type === 'mask';
  try { await inv('overlay_remove', { docId: f.d.id, pageId: f.p.id, overlayId: f.o.id }); } catch (e) { toast(errText(e)); return; }
  S.sel = null; await refresh(f.d); hooks.render(); undoToast(isMask ? '가림을 지웠습니다' : '서명·도장을 지웠습니다');
}
export async function dupObj() {
  const f = findOverlay(); if (!f) return;
  const r = f.o.rect, c = JSON.parse(JSON.stringify(f.o));
  c.rect = { x: clamp(r.x + .02, 0, 1 - r.w), y: clamp(r.y + .02, 0, 1 - r.h), w: r.w, h: r.h };
  await addOverlay(f.d, f.p, c);
}
export async function everyPage() {
  const f = findOverlay(); if (!f) return;
  const same = (a, b) => a.type === b.type && Math.abs(a.rect.x - b.rect.x) < .003 && Math.abs(a.rect.y - b.rect.y) < .003 && Math.abs(a.rect.w - b.rect.w) < .003 && Math.abs(a.rect.h - b.rect.h) < .003 && (a.imageId ?? a.text ?? a.color) === (b.imageId ?? b.text ?? b.color);
  const ids = vis(f.d).filter(p => p.id !== f.p.id && !p.overlays.some(o => same(o, f.o))).map(p => p.id);
  if (!ids.length) { toast('모든 쪽에 이미 들어 있습니다'); return; }
  try { await inv('overlay_repeat', { docId: f.d.id, pageId: f.p.id, overlayId: f.o.id, target: ids }); } catch (e) { toast(errText(e)); return; }
  await refresh(f.d); hooks.render(); undoToast(`나머지 ${ids.length}쪽의 같은 자리에 넣었습니다`);
}
let nudgeTimer = null, nudgeFor = null;
export function nudge(key, big) {
  const f = findOverlay(); if (!f) return;
  const box = pboxEl(f.p.id); if (!box) return;
  const step = big ? 10 : 1, [sx, sy] = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[key];
  const [dx, dy] = viewDeltaToBase(f.p, sx / box.offsetWidth, sy / box.offsetHeight);
  const r = f.o.rect; f.o.rect = { ...r, x: clamp(r.x + dx, 0, 1 - r.w), y: clamp(r.y + dy, 0, 1 - r.h) };
  paintPage(f.d, f.p);
  /* 연속으로 누르는 동안은 한 번의 이동으로 합쳐 저장한다(되돌리기 한 번에 전체) */
  clearTimeout(nudgeTimer); nudgeFor = S.sel;
  nudgeTimer = setTimeout(async () => { const g = findOverlay(nudgeFor); if (g) await commit(g.d, g.p, g.o); }, 350);
}
export const flushNudge = async () => { if (nudgeTimer) { clearTimeout(nudgeTimer); nudgeTimer = null; const g = findOverlay(nudgeFor); if (g) await commit(g.d, g.p, g.o); } };

/* ---------- 글자 상자 ---------- */
export function measureText(p, o) {
  const m = document.createElement('div'); m.className = 'measure';
  m.style.fontSize = o.fontSizePt + 'px'; m.style.fontWeight = o.bold ? 700 : 400; m.style.maxWidth = p.wPt * .7 + 'px';
  m.textContent = o.text || ' '; document.body.append(m);
  const w = m.offsetWidth, h = m.offsetHeight; m.remove();
  return { w: clamp((w * 1.06 + 6) / p.wPt, .02, .9), h: clamp((h + 2) / p.hPt, .015, .9) };
}
export function dlgEditText(sel) {
  const f = findOverlay(sel); if (!f) return;
  openDlg({
    title: '글자 고치기', sm: 1,
    body: `<div class="field"><label for="et">내용</label><input type="text" id="et" autofocus value="${esc(f.o.text)}"></div>`,
    buttons: [{ t: '취소' }, { t: '바꾸기', c: 'pri', f: async () => {
      const t = $('#et').value.trim(); if (!t) { toast('내용을 입력해 주세요'); return; }
      closeDlg(); if (t === f.o.text) return;
      const o = { ...f.o, text: t }, m = measureText(f.p, o);
      o.rect = { x: clamp(o.rect.x, 0, 1 - m.w), y: clamp(o.rect.y, 0, 1 - m.h), w: m.w, h: m.h };
      await commit(f.d, f.p, o);
    } }],
    init: () => $('#et').select(),
  });
}

/** 선택한 글자의 크기·색·굵기를 바꾼다. 다음에 넣는 글자에도 같은 모양을 쓴다 */
const textStyle = { fontSizePt: 14, color: '#000000', bold: false };
export async function setTextStyle(patch) {
  const f = findOverlay(); if (!f || f.o.type !== 'text') return;
  Object.assign(textStyle, patch);
  const o = { ...f.o, ...patch }, m = measureText(f.p, o);
  o.rect = { x: clamp(o.rect.x, 0, 1 - m.w), y: clamp(o.rect.y, 0, 1 - m.h), w: m.w, h: m.h };
  await commit(f.d, f.p, o);
}

/* ---------- 놓을 곳 고르기(배치 모드) ---------- */
let placing = null;
export const isPlacing = () => !!placing;
function hintEl(text) {
  let h = document.getElementById('placehint');
  if (!text) { h?.remove(); return; }
  if (!h) { h = document.createElement('div'); h.id = 'placehint'; h.setAttribute('role', 'status'); document.body.append(h); }
  h.textContent = text;
}
/** 곧바로 가운데에 넣지 않고, 쪽에서 놓을 곳을 클릭하게 한다(Enter: 보이는 가운데, Esc: 취소) */
export function armPlace(build, label) {
  if (!D()) return;
  placing = { build, label };
  document.body.classList.add('placing');
  hintEl(`${label}: 쪽에서 놓을 곳을 클릭하세요 · Enter 보이는 가운데 · Esc 취소`);
}
export function cancelPlace() { if (!placing) return; placing = null; document.body.classList.remove('placing'); hintEl(''); }
/** Enter: 화면에 보이는 가운데에 넣는다 */
export async function placeArmedHere() { const pl = placing; if (!pl) return; cancelPlace(); await placeVisible(pl.build); }

/* ---------- 넣기 ---------- */
/* ---------- 클릭한 자리에서 바로 타이핑 ---------- */
let lastPoint = { x: innerWidth / 2, y: innerHeight / 2 };
addEventListener('pointerdown', e => { if (e.target.id !== 'typein') lastPoint = { x: e.clientX, y: e.clientY }; }, true);
function typeAt(p) {
  document.getElementById('typein')?.blur();
  const i = document.createElement('input');
  i.id = 'typein'; i.type = 'text'; i.placeholder = '글자를 입력하고 Enter'; i.setAttribute('aria-label', '넣을 글자'); i.autocomplete = 'off';
  i.style.left = `${Math.max(4, Math.min(lastPoint.x, innerWidth - 270))}px`; i.style.top = `${Math.max(4, lastPoint.y - 16)}px`;
  document.body.append(i);
  return new Promise(resolve => {
    let done = false;
    const end = keep => { if (done) return; done = true; const t = i.value.trim(); i.remove(); if (!keep || !t) return resolve(null); const ov = mk.text(t, 'text')(p); ov.fromStart = true; resolve(ov); };
    i.addEventListener('keydown', e => { e.stopPropagation(); if (e.isComposing) return; if (e.key === 'Enter') { e.preventDefault(); end(true); } else if (e.key === 'Escape') { e.preventDefault(); end(false); } });
    setTimeout(() => { i.focus(); i.addEventListener('blur', () => end(true)); }, 60);
  });
}
/** 툴바의 "글자 입력": 쪽을 클릭하면 그 자리에서 타이핑한다 */
export const armText = () => armPlace(typeAt, '글자 입력');

/** (u,v)=보이는 쪽 안 위치(0~1) 가운데로 오브젝트를 만든다. spec: {kind, ...} -> Overlay */
export async function placeOverlay(d, p, u, v, build) {
  const ov = await build(p); if (!ov) return null;
  let [cx, cy] = viewToBase(p, u, v); const r = ov.rect;
  // 타이핑한 글자는 클릭한 곳에서 시작한다(회전하지 않은 쪽). 그 밖에는 클릭한 곳이 가운데
  if (ov.fromStart) { const [ex, ey] = viewToBase(p, 1, 0); if (Math.abs(ex - 1) < .001 && Math.abs(ey) < .001) cx += r.w / 2; delete ov.fromStart; }
  let x = clamp(cx - r.w / 2, 0, 1 - r.w), y = clamp(cy - r.h / 2, 0, 1 - r.h);
  while (p.overlays.some(o => o.type === ov.type && Math.abs(o.rect.x - x) < .01 && Math.abs(o.rect.y - y) < .01) && y + .03 < 1 - r.h) { y += .03; x = clamp(x + .03, 0, 1 - r.w); }
  ov.rect = { x, y, w: r.w, h: r.h };
  setCur(d, p.id);
  const res = await addOverlay(d, p, ov);
  $('#stage').focus({ preventScroll: true });
  return res;
}
/** 화면에 가장 넓게 보이는 쪽의, 보이는 부분 가운데에 넣는다 */
export async function placeVisible(build) {
  const d = D(); if (!d) return null;
  const o = visibleSpot(d); if (!o.p) return null;
  return placeOverlay(d, o.p, o.u, o.v, build);
}
export const mk = {
  image: (imageId, wPx, hPx, kind, wNorm) => p => ({ type: 'image', rect: { x: 0, y: 0, w: wNorm, h: wNorm * (p.wPt / p.hPt) * (hPx / wPx) }, imageId, opacity: 1, kind }),
  date: () => p => { const o = { type: 'text', text: todayText(), fontSizePt: 12, color: '#000000', bold: false, align: 'left', kind: 'date', rect: { x: 0, y: 0, w: .1, h: .02 } }; const m = measureText(p, o); o.rect = { x: 0, y: 0, ...m }; return o; },
  check: () => p => ({ type: 'check', color: '#000000', rect: { x: 0, y: 0, w: .04, h: .04 * (p.wPt / p.hPt) } }),
  text: (text, kind) => p => { const o = { type: 'text', text, ...textStyle, align: 'left', kind, rect: { x: 0, y: 0, w: .1, h: .02 } }; const m = measureText(p, o); o.rect = { x: 0, y: 0, ...m }; return o; },
  highlight: () => () => ({ type: 'highlight', color: '#ffe600', opacity: .4, rect: { x: 0, y: 0, w: .4, h: .026 } }),
};
