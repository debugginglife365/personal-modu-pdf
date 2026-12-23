// 앱 상태. 문서의 진짜 상태는 Rust 쪽 세션이고, 여기는 그 사본(st)과 화면 상태만 가진다.
import { clamp } from './util.js';

/** 쪽 위 항목(서명·글자·이미지 등)을 다루는 화면 */
export const isPut = (m = S.mode) => m === 'sign' || m === 'insert';
export const S = {
  docs: [], active: null, mode: 'viewer', prevMode: null, launchPending: true, opening: 0,
  zoom: 1, fit: 'width', fitMax: null, tool: 'select', space: false,
  sideFocus: false, side: true, sideTab: 'thumb', thumb: 126,
  sel: null,                 // 선택한 오버레이 {docId,pageId,id}
  maskColor: '#000000', find: null,
  settings: { checkUpdatesOnStart: true, theme: 'system', viewMode: 'continuous', defaultDpi: 200, ocr: { engine: 'windows', localBaseUrl: 'http://localhost:11434', localModel: '', claudeModel: 'claude-sonnet-5-5' }, recentFiles: [] },
  info: { version: '', os: '', repo: '' },
  ocr: { external: false, keySet: false, engines: [] },   // 외부 OCR 허용은 메모리에만(앱을 닫으면 꺼짐)
  vault: { items: [], status: { protected: true, count: 0, dir: '' } }, vaultSel: null,
  update: { state: 'none', version: '', notes: '', open: false, downloaded: 0, total: 0, unavailable: false, checking: false },
  tf: { q: '', cat: '전체' },
};
/** 화면 다시 그리기 함수들(main.js가 채운다). 모듈끼리 순환 참조를 피하려고 여기에 둔다 */
export const hooks = {};

export const D = () => S.docs.find(d => d.id === S.active) || null;
export const docById = id => S.docs.find(d => d.id === id) || null;
export const shownDocs = () => S.docs.filter(d => !d.hidden);
/** 삭제 표시가 된 쪽은 화면에서 숨긴다(되돌리기로 복원) */
export const vis = d => (d ? d.st.pages.filter(p => !p.deleted) : []);
export const pageById = (d, id) => d.st.pages.find(p => p.id === id) || null;
export const curIndex = d => { const v = vis(d); const i = v.findIndex(p => p.id === d.curId); return i < 0 ? 0 : i; };
export const curPage = d => vis(d)[curIndex(d)] || null;
export const isDirty = d => !!(d && (d.st.dirty || d.forceDirty));
export const hasMasks = d => vis(d).some(p => p.hasMask || p.overlays.some(o => o.type === 'mask'));
export const maskCount = d => vis(d).reduce((a, p) => a + p.overlays.filter(o => o.type === 'mask').length, 0);

export function makeDoc(st, o = {}) {
  const v = st.pages.filter(p => !p.deleted);
  return { id: st.id, st, sel: new Set(), anchor: null, focus: null, curId: v[0]?.id ?? null, lastIdx: 0, cands: null, forceDirty: !!o.forceDirty, hidden: !!o.hidden, pend: { wm: null, pnum: null }, warn: null };
}
/** 백엔드가 준 새 문서 상태를 반영(선택·현재 쪽 보정) */
export function setDocState(d, st) {
  d.st = st;
  const v = vis(d), ids = new Set(v.map(p => p.id));
  d.sel = new Set([...d.sel].filter(i => ids.has(i)));
  if (d.focus != null && !ids.has(d.focus)) d.focus = null;
  if (d.anchor != null && !ids.has(d.anchor)) d.anchor = null;
  if (!ids.has(d.curId)) d.curId = v[clamp(d.lastIdx, 0, Math.max(0, v.length - 1))]?.id ?? null;
  else d.lastIdx = v.findIndex(p => p.id === d.curId);
  if (S.sel && S.sel.docId === d.id) {
    const p = pageById(d, S.sel.pageId);
    if (!p || p.deleted || !p.overlays.some(o => o.id === S.sel.id)) S.sel = null;
  }
}
export function setCur(d, id) { d.curId = id; const i = vis(d).findIndex(p => p.id === id); if (i >= 0) d.lastIdx = i; }
export function findOverlay(sel = S.sel) {
  if (!sel) return null;
  const d = docById(sel.docId); if (!d) return null;
  const p = pageById(d, sel.pageId); if (!p) return null;
  const o = p.overlays.find(o => o.id === sel.id);
  return o ? { d, p, o } : null;
}
