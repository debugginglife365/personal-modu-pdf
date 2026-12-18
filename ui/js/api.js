// Tauri 명령 어댑터. 모든 호출은 여기를 거친다(규격: docs/API.md).
const T = window.__TAURI__;
if (!T) console.warn('Tauri 환경이 아닙니다');
const norm = e => (e && typeof e === 'object' && e.code ? e : { code: 'INTERNAL', message: typeof e === 'string' ? e : (e && e.message) || '알 수 없는 오류' });
export async function inv(cmd, args) {
  if (!T) throw norm('앱 안에서만 쓸 수 있습니다');
  try { return await T.core.invoke(cmd, args); } catch (e) { throw norm(e); }
}
export const listen = (name, fn) => (T ? T.event.listen(name, e => fn(e.payload)) : Promise.resolve(() => {}));
/** Windows(WebView2)는 http://modupdf.localhost, 그 밖은 modupdf://localhost */
const base = navigator.userAgent.includes('Windows') ? 'http://modupdf.localhost' : 'modupdf://localhost';
const qs = o => Object.entries(o).filter(([, v]) => v != null).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&');
export const pageUrl = (doc, page, o = {}) => `${base}/page/${doc}/${page}?${qs(o)}`;
export const thumbUrl = (doc, page, o = {}) => `${base}/thumb/${doc}/${page}?${qs(o)}`;
export const imageUrl = id => `${base}/image/${id}`;
export const vaultUrl = id => `${base}/vault/${id}`;
export const errText = e => (e && e.message) || '알 수 없는 오류';
