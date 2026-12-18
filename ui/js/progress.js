// 진행 창(저장·나누기·그림 변환·OCR). 백엔드의 job-progress / ocr-progress 이벤트로 막대를 채운다.
import { $, esc } from './util.js';
import { openDlg, closeDlg } from './kit.js';

let active = null;
export function onProgress(p) {
  if (!active) return;
  const total = p.total || 0, e = $('#pg'); if (e && total) e.style.width = Math.min(100, (p.done / total) * 100) + '%';
  if (p.label && $('#ps') && active.useLabel) $('#ps').textContent = p.label;
}
/** 닫을 때 부르는 end()를 돌려준다 */
export function runProgress(title, label, _jobs, o = {}) {
  openDlg({ title, sm: 1, sticky: 1, body: `<div class="bar" role="progressbar" aria-label="진행"><i id="pg"></i></div><p class="sub" id="ps">${esc(label)}</p>`, buttons: [{ t: o.btn || '진행 중…', c: '' }] });
  $('#db0').disabled = true;
  active = { useLabel: !!o.useLabel };
  return () => { active = null; closeDlg(); };
}
