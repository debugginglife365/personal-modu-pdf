// 좌표 변환. 규칙은 docs/API.md §0. 오버레이 좌표는 기본 쪽(자르기 전, 사용자 회전 전) 정규화 좌표.
import { clamp } from './util.js';
export const K = 96 / 72; // pt -> CSS px (100% 보기)
const m = c => c || { l: 0, t: 0, r: 0, b: 0 };
export const isSide = p => p.rot % 180 !== 0;
/** 화면에 보이는 쪽 크기(px). 자르기·회전 반영 */
export function viewSize(p, zoom) {
  const c = m(p.crop);
  let w = p.wPt * (1 - c.l - c.r), h = p.hPt * (1 - c.t - c.b);
  if (isSide(p)) [w, h] = [h, w];
  return { w: w * zoom * K, h: h * zoom * K };
}
/** 기본 쪽 좌표 -> 보이는 영역 좌표(0~1) */
export function baseToView(p, x, y) {
  const c = m(p.crop), cx = (x - c.l) / (1 - c.l - c.r), cy = (y - c.t) / (1 - c.t - c.b);
  switch (((p.rot % 360) + 360) % 360) {
    case 90: return [1 - cy, cx];
    case 180: return [1 - cx, 1 - cy];
    case 270: return [cy, 1 - cx];
    default: return [cx, cy];
  }
}
export function viewToBase(p, u, v) {
  const c = m(p.crop);
  let cx, cy;
  switch (((p.rot % 360) + 360) % 360) {
    case 90: [cx, cy] = [v, 1 - u]; break;
    case 180: [cx, cy] = [1 - u, 1 - v]; break;
    case 270: [cx, cy] = [1 - v, u]; break;
    default: [cx, cy] = [u, v];
  }
  return [c.l + cx * (1 - c.l - c.r), c.t + cy * (1 - c.t - c.b)];
}
export function rectToView(p, r) {
  const a = baseToView(p, r.x, r.y), b = baseToView(p, r.x + r.w, r.y + r.h);
  const x = Math.min(a[0], b[0]), y = Math.min(a[1], b[1]);
  return { x, y, w: Math.abs(a[0] - b[0]), h: Math.abs(a[1] - b[1]) };
}
export function rectFromView(p, r) {
  const a = viewToBase(p, r.x, r.y), b = viewToBase(p, r.x + r.w, r.y + r.h);
  const x = Math.min(a[0], b[0]), y = Math.min(a[1], b[1]);
  return { x, y, w: Math.abs(a[0] - b[0]), h: Math.abs(a[1] - b[1]) };
}
export const clampView = (r, lo = 0, hi = 1) => {
  const w = Math.min(r.w, hi - lo), h = Math.min(r.h, hi - lo);
  return { x: clamp(r.x, lo, hi - w), y: clamp(r.y, lo, hi - h), w, h };
};
/** 방향키 이동량(화면 기준 dx,dy)을 기본 쪽 기준으로 */
export function viewDeltaToBase(p, dx, dy) {
  const o = viewToBase(p, 0, 0), q = viewToBase(p, dx, dy);
  return [q[0] - o[0], q[1] - o[1]];
}
/** 두 사각형이 겹치는 비율(첫 번째 기준) */
export function overlapRatio(a, b) {
  const w = Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)), h = Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y));
  return a.w * a.h > 0 ? (w * h) / (a.w * a.h) : 0;
}
/** 쪽 위 오버레이 id별 회전(CSS 도) 반환은 쪽 rot 그대로 */
