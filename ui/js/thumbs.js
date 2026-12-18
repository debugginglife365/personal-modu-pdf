// 썸네일 상자(보이는 것만 불러온다)
import { $$, clamp } from './util.js';
import { thumbUrl } from './api.js';
import { viewSize } from './geom.js';

let io = null; const roots = new Set();
function hash(s) { let h = 0; for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) | 0; return (h >>> 0).toString(36); }
export const thumbKey = p => hash(JSON.stringify([p.rot, p.crop, p.adjust, p.overlays, p.src]));
/** 상자 안에 들어갈 크기로 맞춘 썸네일 HTML. maxW×maxH 안에 쪽 비율대로 */
export function thumbHTML(d, p, maxW, maxH, extra = '') {
  const s = viewSize(p, 1), k = Math.min(maxW / s.w, maxH / s.h), w = Math.round(s.w * k), h = Math.round(s.h * k);
  const px = clamp(Math.round(w * (window.devicePixelRatio || 1) / 32) * 32, 64, 640);
  return `<div class="tbox ${extra}" style="width:${w}px;height:${h}px"><img alt="" draggable="false" data-src="${thumbUrl(d.id, p.id, { w: px, v: thumbKey(p) })}"></div>`;
}
/** root 안의 img[data-src]를 화면에 보일 때 불러온다 */
export function lazyThumbs(root, scroller) {
  if (!('IntersectionObserver' in window)) { $$('img[data-src]', root).forEach(i => { i.src = i.dataset.src; }); return; }
  const o = new IntersectionObserver(es => es.forEach(e => { if (e.isIntersecting) { const i = e.target; if (i.dataset.src) { i.src = i.dataset.src; delete i.dataset.src; } o.unobserve(i); } }), { root: scroller, rootMargin: '300px' });
  $$('img[data-src]', root).forEach(i => o.observe(i));
  return o;
}
