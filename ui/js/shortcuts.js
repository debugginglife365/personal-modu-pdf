// 키보드: 글자 키는 event.code(한글 입력 상태에서도 동작). WebView2 기본 단축키는 막고 앱 동작으로 바꾼다.
import { $ } from './util.js';
import { S, D, hooks, vis, findOverlay, isPut } from './state.js';
import { dlgOpen, getDlg, closeDlg, menuOpen, closeMenu, menuKey } from './kit.js';
import { hasGesture, cancelGesture } from './gesture.js';
import { selectObj, delObj, dupObj, nudge, dlgEditText, isPlacing, cancelPlace, placeArmedHere } from './edit.js';
import { setSel, arrowOrganize, toggleFocus } from './organize.js';
import { rotate, delPages, dupPages, copyPages, pastePages, pasteImage } from './docs.js';
import { vaultDel } from './sign.js';
import { dlgHelp } from './settings.js';
import { wordFind } from './mask.js';
import { gotoPage } from './viewer.js';

/** 입력칸 안인가(슬라이더·체크·라디오는 제외: 사용 뒤에도 Delete와 단축키가 동작해야 한다) */
const inField = t => !!t?.matches?.('input:not([type=range]):not([type=checkbox]):not([type=radio]):not([type=button]),select,textarea');

export function initShortcuts(A) {
  addEventListener('keydown', e => {
    if (e.target.id === 'typein') return;   // 입력 상자가 Enter·Esc를 직접 처리한다(Esc가 blur로 저장되지 않게)
    const k = e.key, code = e.code, ctrl = e.ctrlKey || e.metaKey, d = D(), t = e.target;
    if (e.isComposing) return;
    const stop = () => e.preventDefault();
    /* WebView2 기본 동작 차단: 새로고침·개발자 도구·찾기·인쇄·저장·열기·확대 등은 앱 동작으로 대신한다.
       복사·붙여넣기·잘라내기와 입력칸 안의 편집 키는 그대로 둔다 */
    const edit = ['KeyC', 'KeyV', 'KeyX'].includes(code) || (inField(t) && ['KeyA', 'KeyZ', 'KeyY'].includes(code));
    if (/^F(3|4|5|6|7|8|11|12)$/.test(k) || (ctrl && !edit && (code.startsWith('Key') || /^[-+=0]$/.test(k) || code.startsWith('Numpad'))) || (e.altKey && /^Arrow(Left|Right)$/.test(k))) stop();
    /* 슬라이더에 포커스가 있어도 방향키 말고는 평소 단축키가 동작한다 */
    if (t.matches?.('input[type=range]') && /^(Arrow|Home|End|Page)/.test(k)) return;

    if (k === 'Enter' && isPlacing() && !dlgOpen() && !inField(t)) { stop(); placeArmedHere(); return; }

    if (k === 'Escape') {
      stop();
      if (hasGesture()) { cancelGesture(); return; }
      if (isPlacing()) { cancelPlace(); return; }
      if (menuOpen()) { closeMenu(); return; }
      if (dlgOpen()) { if (!getDlg().sticky) closeDlg(); return; }
      if (S.find) { A.findClose(); return; }
      if (S.mode === 'tools') { A.toolsBack(); return; }
      if (document.body.classList.contains('fs')) { A.exitFs(); return; }
      if (S.update.open) { S.update.open = false; hooks.renderUpdate(); return; }
      if (S.sel) { selectObj(null); return; }
      if (d && S.mode === 'organize') { setSel([]); return; }
      if (d?.cands) { A.candCancel(); return; }
      if (inField(t)) t.blur();
      return;
    }
    if (menuOpen()) { menuKey(e); return; }
    if (dlgOpen()) {
      /* 대화상자 안에서는 앱 단축키가 새지 않는다. 포커스 가둠과 Enter는 #modal 쪽에서 처리 */
      return;
    }
    if (k === 'F1' || (!inField(t) && k === '?')) { stop(); dlgHelp(); return; }
    if (ctrl && code === 'KeyO') { stop(); A.openFile(); return; }
    if (ctrl && code === 'KeyS') { stop(); A.save(); return; }
    if (ctrl && code === 'KeyP') { stop(); A.print(); return; }
    if (ctrl && code === 'KeyF') { stop(); A.find(); return; }
    if (ctrl && code === 'KeyW') { stop(); if (d) A.closeTab(d.id); return; }
    if (ctrl && k === 'Tab') { stop(); A.nextTab(e.shiftKey ? -1 : 1); return; }
    if (!d && S.mode !== 'tools' && ctrl && code === 'KeyV' && !inField(t)) { stop(); if (!e.repeat) pasteImage(true); return; }
    if (!d || S.mode === 'tools') return;
    if (ctrl && (k === '+' || k === '=' || k === '-' || k === '0' || code === 'NumpadAdd' || code === 'NumpadSubtract')) { stop(); A.zoomKey(k === '-' || code === 'NumpadSubtract' ? -1 : k === '0' ? 0 : 1); return; }
    if (ctrl && code === 'KeyG') { stop(); if (S.mode === 'organize') A.mode('viewer'); const n = $('#pageno'); n?.focus(); n?.select(); return; }
    if (k === 'F3') { stop(); S.find ? A[e.shiftKey ? 'findPrev' : 'findNext']() : A.find(); return; }
    if (k === 'F4') { stop(); A.side(); return; }
    const fm = { F5: 'viewer', F6: 'organize', F7: 'mask', F8: 'sign', F9: 'insert' }[k]; if (fm) { stop(); A.mode(fm); return; }
    if (k === 'F11') { stop(); document.body.classList.contains('fs') ? A.exitFs() : A.fullscreen(); return; }
    if (t.id === 'pageno') { if (k === 'Enter') { stop(); const n = parseInt(t.value, 10); t.blur(); if (n) gotoPage(n - 1); } return; }
    if (t.id === 'word' && k === 'Enter') { stop(); wordFind(); return; }
    if (t.id === 'q') { if (k === 'Enter') { stop(); A[e.shiftKey ? 'findPrev' : 'findNext'](); } return; }
    if (inField(t)) return;
    if (ctrl && code === 'KeyZ') { stop(); cancelGesture(); e.shiftKey ? A.redo() : A.undo(); return; }
    if (ctrl && code === 'KeyY') { stop(); A.redo(); return; }
    if (k === 'Delete' || k === 'Backspace') {
      stop();
      /* 선택한 오브젝트가 있으면 그것을 지운다. 뷰어에서는 쪽을 지우지 않는다 */
      if (S.sel) { delObj(); return; }
      const v = t.closest?.('[data-vault]');
      if (v && v.dataset.vault && !v.dataset.vault.startsWith('q-')) { vaultDel(v.dataset.vault); return; }
      if (S.mode === 'organize' || (S.sideFocus && d.sel.size)) delPages();
      return;
    }
    if ((k === 'Enter' || k === ' ') && t.closest?.('button,[data-act]')) { if (t.matches('[data-act]:not(button)')) { stop(); A[t.dataset.act]?.(t.dataset.arg, t); } return; }
    /* 쪽 복사·붙여넣기. 화면의 글자를 골라 둔 경우의 Ctrl+C는 글자 복사 그대로 */
    const pages = S.mode === 'organize' || S.mode === 'viewer' || S.sideFocus;
    if (ctrl && code === 'KeyC') { if (pages && d.sel.size && !String(getSelection())) { stop(); if (!e.repeat) copyPages(); } return; }
    /* 그림이 있으면: 썸네일·페이지 정리에서는 새 쪽, 본문에서는 쪽 위에. 그림이 없으면 복사한 쪽 */
    if (ctrl && code === 'KeyV') {
      stop();
      if (!e.repeat) { if (S.mode === 'organize' || S.sideFocus) pastePages(); else pasteImage(false).then(done => { if (!done && pages) pastePages(); }); }
      return;
    }
    if (S.sideFocus && S.mode !== 'organize' && ctrl && code === 'KeyA') { stop(); A.selAll(); return; }
    if (S.mode === 'organize') {
      if (ctrl && code === 'KeyA') { stop(); A.selAll(); return; }
      if (ctrl && code === 'KeyD') { stop(); dupPages(); return; }
      if (['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(k)) { stop(); arrowOrganize(e); return; }
      if (k === 'Enter') { stop(); A.openInViewer(d.focus); return; }
      if (k === ' ') { stop(); toggleFocus(); return; }
      if (!ctrl && code === 'KeyR') { stop(); rotate(e.shiftKey ? -90 : 90); return; }
      if (k === 'ContextMenu' || (e.shiftKey && k === 'F10')) { stop(); const c = $(`.card[data-card="${d.focus}"]`) || $('.card'); if (c) { const r = c.getBoundingClientRect(); A.contextFor(r.left + 40, r.top + 40, c); } return; }
      return;
    }
    if (k === 'Enter' && S.sel && isPut() && !t.closest?.('button')) { const f = findOverlay(); if (f && f.o.type === 'text') { stop(); dlgEditText(S.sel); return; } }
    if (S.sel && k.startsWith('Arrow')) { stop(); nudge(k, e.shiftKey); return; }
    if (ctrl && code === 'KeyD') { stop(); dupObj(); return; }
    if (ctrl && code === 'KeyA') { stop(); A.selectText(); return; }
    if (ctrl) return;
    if (code === 'KeyR') { rotate(e.shiftKey ? -90 : 90); return; }
    if (code === 'KeyH' && S.mode === 'viewer') { A.toolHand(); return; }
    if (code === 'KeyV' && S.mode === 'viewer') { A.toolSelect(); return; }
    if (k === ' ' && S.mode === 'viewer') { stop(); if (!S.space) { S.space = true; $('#stage').classList.add('hand'); } return; }
    if (k === 'PageUp' || k === 'ArrowLeft') { stop(); A.prevPage(); return; }
    if (k === 'PageDown' || k === 'ArrowRight') { stop(); A.nextPage(); return; }
    if (k === 'Home') { stop(); gotoPage(0); return; }
    if (k === 'End') { stop(); gotoPage(vis(d).length - 1); }
  }, true);
  addEventListener('keyup', e => { if (e.key === ' ' && S.space) { S.space = false; if (S.tool !== 'hand') $('#stage').classList.remove('hand'); } });
  addEventListener('blur', () => { S.space = false; });
  /* 기본 오른쪽 클릭 메뉴는 쓰지 않는다(앱 메뉴만) */
  addEventListener('contextmenu', e => { if (e.target.closest?.('input,textarea')) return; e.preventDefault(); });
}
