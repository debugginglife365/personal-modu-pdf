// 왼쪽 패널: 썸네일 / 목차
import { $, esc } from './util.js';
import { S, D, vis, curIndex } from './state.js';
import { inv } from './api.js';
import { thumbHTML, lazyThumbs } from './thumbs.js';
import { syncCur } from './viewer.js';

const toc = { key: '', items: null };
export function renderSide() {
  const d = D(), s = $('#side');
  const show = d && S.side && S.mode !== 'organize' && S.mode !== 'tools';
  s.style.display = show ? '' : 'none';
  if (!show) { s.innerHTML = ''; return; }
  const top = $('#sidelist')?.scrollTop || 0, w = matchMedia('(max-width:1180px)').matches ? 92 : 112, v = vis(d), cur = curIndex(d);
  let list;
  if (S.sideTab === 'thumb') list = v.map((p, i) => `<div class="sthumb ${i === cur ? 'cur' : ''}" data-goto="${i}" data-idx="${i}" role="button" aria-label="${i + 1}쪽으로 이동">${thumbHTML(d, p, w, w * 1.414)}<span class="sub">${i + 1}</span></div>`).join('');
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
