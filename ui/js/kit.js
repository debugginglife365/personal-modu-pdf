// 토스트·툴팁·메뉴·대화상자
import { $, $$, esc, clamp } from './util.js';
import { ic } from './icons.js';
import { S, D, hooks } from './state.js';

/* ---------- 토스트 ---------- */
export function toast(text, label, fn, ms) {
  const t = document.createElement('div'); t.className = 'toast';
  t.innerHTML = `<span>${esc(text)}</span>`;
  if (label) { const b = document.createElement('button'); b.textContent = label; b.onclick = () => { t.remove(); fn(); }; t.append(b); } else t.style.paddingRight = '16px';
  const box = $('#toasts'); box.append(t);
  while (box.children.length > 2) box.firstChild.remove();
  setTimeout(() => t.remove(), ms || (label ? 7000 : 2800));
  return t;
}
/** 되돌리기 토스트: 그 작업·그 문서에만 유효. 문서를 바꾸거나 다른 작업을 하면 닫힌다 */
export function undoToast(text) {
  const d = D(); if (!d) return toast(text);
  const id = d.id, rev = d.st.rev;
  const t = toast(text, '되돌리기', () => { const c = D(); if (c && c.id === id && c.st.rev === rev) hooks.undo(); });
  t.dataset.doc = id; t.dataset.rev = rev;
  return t;
}
export function pruneToasts() {
  const d = D();
  $$('.toast[data-doc]').forEach(t => { if (!d || +t.dataset.doc !== d.id || +t.dataset.rev !== d.st.rev) t.remove(); });
}

/* ---------- 툴팁: 대상 위쪽, 화면 밖으로 나가지 않게. title 속성은 쓰지 않는다 ---------- */
let tipT = null;
export function hideTip() { clearTimeout(tipT); $('#tip').style.display = 'none'; }
function showTip(el) {
  const t = $('#tip'); if (!el.isConnected || !el.dataset.tip) return;
  t.textContent = el.dataset.tip; t.style.display = 'block';
  const r = el.getBoundingClientRect(), w = t.offsetWidth, h = t.offsetHeight;
  t.style.left = clamp(r.left + r.width / 2 - w / 2, 6, innerWidth - w - 6) + 'px';
  t.style.top = (r.top - h - 7 >= 4 ? r.top - h - 7 : r.bottom + 7) + 'px';
}
export function initTips() {
  document.addEventListener('pointerover', e => { const el = e.target.closest?.('[data-tip]'); hideTip(); if (el && !e.buttons) tipT = setTimeout(() => showTip(el), 300); });
  document.addEventListener('focusin', e => { const el = e.target.closest?.('[data-tip]'); if (el && el.matches(':focus-visible')) showTip(el); });
  document.addEventListener('focusout', hideTip);
  document.addEventListener('pointerdown', hideTip);
}

/* ---------- 메뉴 ---------- */
export const menuOpen = () => $('#menu').style.display === 'block';
export function showMenu(x, y, items) {
  const m = $('#menu'); hideTip();
  m.innerHTML = items.map((it, i) => it ? `<button role="menuitem" data-mi2="${i}" ${it[3] ? 'disabled' : ''}><span>${it[0]}</span>${it[2] ? `<span class="k">${it[2]}</span>` : ''}</button>` : '<hr>').join('');
  m.style.display = 'block';
  m.style.left = Math.max(8, Math.min(x, innerWidth - m.offsetWidth - 8)) + 'px';
  m.style.top = Math.max(8, Math.min(y, innerHeight - m.offsetHeight - 8)) + 'px';
  m.onclick = e => { const b = e.target.closest('[data-mi2]'); if (!b) return; e.stopPropagation(); closeMenu(); items[+b.dataset.mi2][1](); };
  m.querySelector('button:not(:disabled)')?.focus();
}
export function closeMenu() { $('#menu').style.display = 'none'; }
export function menuKey(e) {
  const k = e.key;
  if (k === 'ArrowDown' || k === 'ArrowUp') { e.preventDefault(); const b = $$('#menu button:not(:disabled)'), i = b.indexOf(document.activeElement); b[(i + (k === 'ArrowDown' ? 1 : -1) + b.length) % b.length]?.focus(); }
}

/* ---------- 대화상자 ---------- */
let dlg = null, lastFocus = null;
export const getDlg = () => dlg;
export const dlgOpen = () => !!dlg;
/**
 * openDlg({title, body, buttons:[{t,c,f}], init, sm, sticky, left})
 * 버튼 f가 false를 돌려주거나 예외를 던지면 닫지 않는다. 입력칸에서 Enter = 마지막 기본(pri) 버튼.
 */
export function openDlg(o) {
  closeMenu(); hideTip();
  if (!dlg) lastFocus = document.activeElement;
  dlg = o;
  const m = $('#modal'); m.style.display = 'flex';
  const label = o.title.replace(/<[^>]*>/g, '');
  m.innerHTML = `<div class="dlg ${o.sm ? 'sm' : ''}" role="dialog" aria-modal="true" aria-label="${esc(label)}"><header><span>${o.title}</span><span class="sp"></span><button class="ghost" id="dx" aria-label="닫기">${ic('x')}</button></header><div class="c">${o.body}</div><footer>${o.left || ''}<span class="sp"></span>${o.buttons.map((b, i) => `<button class="${b.c || ''}" id="db${i}">${b.t}</button>`).join('')}</footer></div>`;
  $('#dx').onclick = () => closeDlg();
  o.buttons.forEach((b, i) => { $('#db' + i).onclick = async () => { if (!b.f) { closeDlg(); return; } try { await b.f(); } catch (e) { console.error(e); } }; });
  const f = m.querySelector('[autofocus]') || $('#db' + (o.buttons.length - 1));
  f?.focus();
  o.init && o.init();
  return o;
}
export function closeDlg() {
  const m = $('#modal'); m.style.display = 'none'; m.innerHTML = '';
  const was = dlg; dlg = null; was?.onclose && was.onclose();
  if (lastFocus && lastFocus.isConnected) lastFocus.focus?.();
  lastFocus = null;
}
export function initModal() {
  const m = $('#modal');
  m.addEventListener('pointerdown', e => { if (e.target.id === 'modal' && dlg && !dlg.sticky) closeDlg(); });
  /* 포커스 가둠 + 입력칸 Enter = 기본 버튼 */
  m.addEventListener('keydown', e => {
    if (!dlg) return;
    if (e.key === 'Enter' && !e.isComposing && e.target.matches('input:not([type=file]):not([type=checkbox]):not([type=radio]):not([type=range]),select')) {
      e.preventDefault(); e.stopPropagation();
      const b = $$('#modal footer button.pri').at(-1); if (b && !b.disabled) b.click(); return;
    }
    if (e.key === 'Tab') {
      const f = $$('#modal button:not(:disabled),#modal input:not(:disabled):not([type=hidden]),#modal select:not(:disabled),#modal textarea:not(:disabled),#modal [tabindex="0"]').filter(x => x.offsetParent !== null);
      if (!f.length) return;
      const i = f.indexOf(document.activeElement);
      if (e.shiftKey && i <= 0) { e.preventDefault(); f.at(-1).focus(); } else if (!e.shiftKey && (i === f.length - 1 || i < 0)) { e.preventDefault(); f[0].focus(); }
    }
  });
}
export const val = n => $(`#modal [name="${n}"]:checked`)?.value;
export function radios(name, list, checked) {
  return list.map(x => `<label class="opt"><input type="radio" name="${name}" value="${x[0]}" ${x[0] === checked ? 'checked' : ''}><span><b>${x[1]}</b>${x[2] ? `<br><span class="sub">${x[2]}</span>` : ''}</span></label>`).join('');
}
export function sel1(id, label, list, cur) {
  return `<div class="field"><label for="${id}">${label}</label><select id="${id}">${list.map(o => `<option value="${o[0]}" ${o[0] === cur ? 'selected' : ''}>${o[1]}</option>`).join('')}</select></div>`;
}
export function errorDlg(title, msg, detail) {
  return openDlg({ title, sm: 1, body: `<p>${esc(msg)}</p>${detail ? `<p class="sub">${esc(detail)}</p>` : ''}`, buttons: [{ t: '확인', c: 'pri' }] });
}
