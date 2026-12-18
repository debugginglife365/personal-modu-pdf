// 공통 도우미
export const $ = (s, r = document) => r.querySelector(s);
export const $$ = (s, r = document) => [...r.querySelectorAll(s)];
export const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
export const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
/** 숫자는 #,##0 형식으로 */
export const num = n => Math.round(Number(n) || 0).toLocaleString('en-US');
export const sleep = ms => new Promise(r => setTimeout(r, ms));
export const debounce = (fn, ms) => { let t; const f = (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); }; f.cancel = () => clearTimeout(t); return f; };
export const stem = n => String(n).replace(/\.[^.\\/]+$/, '');
export const baseName = p => String(p).split(/[\\/]/).pop();
export const dirOf = p => { const m = String(p).match(/^(.*)[\\/][^\\/]*$/); return m ? m[1] : ''; };
export function bytesText(b) {
  b = Number(b) || 0;
  if (b < 1024) return num(b) + ' B';
  if (b < 1048576) return num(b / 1024) + ' KB';
  return (b / 1048576).toLocaleString('en-US', { maximumFractionDigits: 1, minimumFractionDigits: 1 }) + ' MB';
}
export const todayText = () => { const d = new Date(); return `${d.getFullYear()}. ${String(d.getMonth() + 1).padStart(2, '0')}. ${String(d.getDate()).padStart(2, '0')}.`; };
/** 쪽 범위 "1-3,5" -> [[0,1,2],[4]] (실패하면 null) */
export function parseRanges(s, max) {
  const g = [];
  for (const part of String(s).split(',').map(x => x.trim()).filter(Boolean)) {
    const m = part.match(/^(\d+)(?:\s*-\s*(\d+))?$/);
    if (!m) return null;
    const a = +m[1], b = +(m[2] || m[1]);
    if (a < 1 || b > max || a > b) return null;
    g.push(Array.from({ length: b - a + 1 }, (_, i) => a - 1 + i));
  }
  return g.length ? g : null;
}
export const isImagePath = p => /\.(png|jpe?g|bmp|gif|tiff?|webp)$/i.test(p);
export const isPdfPath = p => /\.pdf$/i.test(p);
