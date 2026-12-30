// 모두의 PDF 화면 진입점: 전체 그리기, 동작 연결, 파일 끌어놓기, 시작
import { insertInspector } from './insert.js';
import { $, $$, esc, clamp, num, baseName, isImagePath, isPdfPath, debounce } from './util.js';
import { S, D, hooks, vis, curIndex, curPage, shownDocs, isDirty, setCur, pageById, isPut } from './state.js';
import { inv, listen } from './api.js';
import { ic, B } from './icons.js';
import { toast, undoToast, pruneToasts, hideTip, initTips, initModal, openDlg, closeDlg, showMenu, closeMenu, dlgOpen, errorDlg } from './kit.js';
import { track, hasGesture } from './gesture.js';
import { V, renderViewer, gotoPage, syncCur, onScroll, resizeBoxes, getView, setView, repaintFind, scrollToHit, refreshActive, pageEls } from './viewer.js';
import { renderOrganize, setSel, organizeDown, nearest, insLine } from './organize.js';
import { renderSide } from './sidebar.js';
import { editDown, selectObj, delObj, dupObj, everyPage, placeVisible, armText, armPlace, mk } from './edit.js';
import { maskInspector, autoFind, wordFind, candToggle, candSet, candCancel, applyCands, clearPageMasks, setMaskColor } from './mask.js';
import { signInspector, loadVault, vaultDown, vaultDel, vaultClear, dlgSign, vaultActivate } from './sign.js';
import { toolsHTML, bindTools, runTool } from './tools.js';
import { dlgMerge, dlgSplit, dlgImg2Pdf, dlgPdf2Img, dlgPrint, listDrop } from './convert.js';
import { dlgSave, extractPages } from './save.js';
import { dlgOcr, loadEngines } from './ocr.js';
import { dlgSettings, dlgHelp, dlgReleases, applyTheme, toggleTheme, themeTip, privacy } from './settings.js';
import { initUpdates, checkUpdate, renderUpdate, toggleUpdate, upNow, upLater, upRestart, titleLabel } from './update.js';
import { initShortcuts } from './shortcuts.js';
import { openPaths, pickAndOpen, openRecent, closeTab, undo, redo, rotate, delPages, dupPages, insertBlank, reversePages, insertFilesAt, addHere, copyPages, pastePages } from './docs.js';
import { onProgress } from './progress.js';
import { onOcrProgress } from './ocr.js';

/* ---------- 제목줄 ---------- */
function renderTitle() {
  const up = titleLabel(), pv = privacy(), docs = shownDocs();
  $('#title').innerHTML = `<span class="logo"><i>PDF</i><span class="lbl">모두의 PDF</span></span>
  <div id="tabs" role="tablist">${docs.map(d => `<div class="tab ${d.id === S.active ? 'on' : ''}" role="tab" tabindex="0" aria-selected="${d.id === S.active}" data-tab="${d.id}" data-tip="${esc(d.st.name)}${isDirty(d) ? ' · 저장 안 됨' : ''}">${isDirty(d) ? '<i class="dot"></i>' : ''}<span>${esc(d.st.name)}</span><button class="ghost" data-act="closeTab" data-arg="${d.id}" aria-label="${esc(d.st.name)} 탭 닫기">${ic('x')}</button></div>`).join('')}</div>
  ${B('openFile', { i: 'plus', tip: '파일 열기 (Ctrl+O)' })}<span class="sp"></span>
  ${up ? `<button class="pri upbtn" id="upbtn" data-act="showUpdate">${up}</button>` : ''}
  <span class="priv ${pv.warn ? 'warn' : ''}" id="priv" tabindex="0" data-tip="${esc(pv.long)}">${ic('shield')}<span>${pv.short}</span></span>
  ${B('toggleTheme', { i: document.documentElement.dataset.theme === 'dark' ? 'sun' : 'moon', tip: themeTip() })}${B('help', { i: 'help', tip: '단축키 도움말 (F1)' })}${B('settings', { i: 'gear', tip: '설정' })}`;
}
function renderToolbar() {
  const d = D(), m = S.mode, no = !d;
  const modes = [['viewer', '보기', 'F5'], ['organize', '페이지 정리', 'F6'], ['mask', '마스킹', 'F7'], ['sign', '서명·도장', 'F8'], ['insert', '삽입', 'F9']];
  let ctx = '';
  if (m === 'viewer') ctx = B('toolSelect', { i: 'cursor', tip: '글자 선택 (V)', c: S.tool === 'select' ? 'on' : 'ghost', dis: no, pressed: S.tool === 'select' }) + B('toolHand', { i: 'hand', tip: '손도구: 끌어서 이동 (H, 누르는 동안 Space)', c: S.tool === 'hand' ? 'on' : 'ghost', dis: no, pressed: S.tool === 'hand' }) + '<span class="vr"></span>' + B('rotL', { i: 'rl', tip: '왼쪽으로 회전 (Shift+R)', dis: no }) + B('rotR', { i: 'rr', tip: '오른쪽으로 회전 (R)', dis: no }) + B('find', { i: 'search', tip: '본문 검색 (Ctrl+F)', dis: no }) + B('fullscreen', { i: 'full', tip: '전체 화면 (F11)', dis: no });
  if (m === 'organize') { const n = d?.sel.size; ctx = B('rotL', { i: 'rl', tip: '선택 쪽 왼쪽 회전 (Shift+R)', dis: !n }) + B('rotR', { i: 'rr', tip: '선택 쪽 오른쪽 회전 (R)', dis: !n }) + B('dup', { i: 'copy', tip: '복제 (Ctrl+D)', dis: !n }) + B('del', { i: 'trash', tip: '삭제 (Delete)', dis: !n }); }
  if (m === 'mask' || isPut(m)) ctx = B('rotR', { i: 'rr', tip: '이 쪽 회전 (R)', dis: no }) + B('find', { i: 'search', tip: '본문 검색 (Ctrl+F)', dis: no });
  $('#tool').classList.toggle('nodoc', !d);
  $('#tool').innerHTML = `${B('tools', { i: 'grid', t: '모든 도구', c: m === 'tools' ? 'on' : 'ghost', tip: '기능 전체 보기와 검색', pressed: m === 'tools' })}<span class="vr"></span><div class="seg" role="group" aria-label="화면 모드">${modes.map(x => `<button class="${m === x[0] && d ? 'on' : ''}" data-act="mode" data-arg="${x[0]}" aria-pressed="${m === x[0] && !!d}" data-tip="${x[1]} (${x[2]})"${no ? ' disabled' : ''}><span>${x[1]}</span></button>`).join('')}</div>
  <span class="vr"></span>${B('undo', { i: 'undo', tip: '되돌리기 (Ctrl+Z)', dis: !d?.st.canUndo })}${B('redo', { i: 'redo', tip: '다시 실행 (Ctrl+Y)', dis: !d?.st.canRedo })}<span class="vr"></span>${ctx}<span class="sp"></span>
  ${B('ocr', { i: 'ocr', t: 'OCR', tip: '글자 인식: 스캔본을 검색할 수 있게', dis: no })}${B('print', { i: 'print', t: '인쇄', tip: '인쇄 (Ctrl+P)', dis: no })}<span class="vr"></span>${B('dlgMerge', { i: 'merge', t: '합치기', tip: '여러 파일 합치기' })}${B('dlgSplit', { i: 'split', t: '나누기', tip: '파일 나누기', dis: no })}${B('moreMenu', { i: 'tools', tip: '더 보기: 이미지 변환, 인쇄 등' })}
  ${B('save', { i: 'save', t: '저장', c: 'pri', tip: '새 파일로 저장 (Ctrl+S)', dis: no })}`;
}

/* ---------- 오른쪽 패널 ---------- */
function organizeInspector(d) {
  const n = d.sel.size, total = vis(d).length;
  return `<h4>선택 ${num(n)} / ${num(total)}쪽</h4><div class="row">${B('selAll', { t: '전체 선택', c: '' })}${B('selNone', { t: '전체 해제', c: '' })}</div>
  <div class="row" style="margin-top:6px">${B('selOdd', { t: '홀수 쪽', c: '' })}${B('selEven', { t: '짝수 쪽', c: '' })}</div>
  <h4>선택한 쪽</h4><div class="row">${B('rotL', { i: 'rl', t: '왼쪽', c: '', dis: !n })}${B('rotR', { i: 'rr', t: '오른쪽', c: '', dis: !n })}</div><div class="row" style="margin-top:6px">${B('dup', { i: 'copy', t: '복제', c: '', dis: !n })}${B('del', { i: 'trash', t: '삭제', c: 'danger', dis: !n })}</div>
  ${B('extract', { t: '선택한 쪽만 새 파일로', c: 'full', dis: !n })}
  <h4>문서</h4>${B('addHere', { i: 'plus', t: 'PDF·그림 끼워 넣기', c: 'full' })}${B('blank', { t: '빈 쪽 넣기', c: 'full' })}${B('reverse', { t: '순서 거꾸로', c: 'full' })}
  <p class="note" style="margin-top:14px">탐색기에서 파일을 끌어 원하는 쪽 사이에 놓으면 그 자리에 합쳐집니다.</p>`;
}
function renderInsp() {
  const d = D(), el = $('#insp'), show = d && S.mode !== 'viewer' && S.mode !== 'tools';
  el.style.display = show ? '' : 'none';
  if (!show) { el.innerHTML = ''; return; }
  const top = el.scrollTop;
  el.innerHTML = S.mode === 'organize' ? organizeInspector(d) : S.mode === 'mask' ? maskInspector(d) : S.mode === 'sign' ? signInspector(d) : insertInspector(d);
  el.scrollTop = top;
}

/* ---------- 가운데 ---------- */
let stageKey = '';
function homeHTML() {
  const pv = privacy(), rec = S.settings.recentFiles || [];
  return `<div class="home"><div class="dz"><h2>PDF나 그림 파일을 여기에 끌어다 놓으세요</h2><p class="sub">${pv.warn ? pv.short + ' · OCR 실행 때만 확인 후 전송' : '파일은 이 PC 안에서만 처리합니다'}</p>${B('openFile', { i: 'open', t: '파일 열기', c: 'pri' })}</div>
  <div class="quick">${B('dlgMerge', { i: 'merge', t: '파일 합치기', c: '' })}${B('pickSplit', { i: 'split', t: '파일 나누기', c: '' })}${B('pickMask', { i: 'shield', t: '개인정보 마스킹', c: '' })}${B('dlgImg2Pdf', { i: 'img', t: '그림을 PDF로', c: '' })}</div>
  <h4 style="margin:6px 4px">최근 파일</h4><div class="list">${rec.length ? rec.map((r, i) => `<div class="item" data-act="recent" data-arg="${i}" tabindex="0" role="button">${ic('open')}<b>${esc(baseName(r))}</b><span class="sp"></span></div>`).join('') : '<div class="item sub">최근 파일이 없습니다</div>'}</div>
  ${rec.length ? `<div style="text-align:right;margin-top:6px">${B('clearRecent', { t: '최근 목록 지우기' })}</div>` : ''}</div>`;
}
function renderStage() {
  const d = D(), st = $('#stage');
  if (S.opening || (S.launchPending && !d)) {
    st.innerHTML = '<div class="home" role="status"><div class="dz"><h2>파일을 준비하고 있습니다</h2></div></div>';
    stageKey = '';
    return;
  }
  const key = (d ? d.id : 0) + ':' + (S.mode === 'organize' ? 'o' : S.mode === 'tools' ? 't' : 'v'), same = key === stageKey;
  const top = same ? st.scrollTop : 0, left = same ? st.scrollLeft : 0;
  stageKey = key;
  st.classList.toggle('hand', S.mode === 'viewer' && (S.tool === 'hand' || S.space)); st.classList.toggle('editing', S.mode === 'mask' || isPut());
  if (S.mode === 'tools') { st.innerHTML = toolsHTML(); bindTools(); return; }
  if (!d) { st.innerHTML = homeHTML(); return; }
  if (!vis(d).length) { st.innerHTML = `<div class="home"><div class="dz"><h2>모든 쪽을 삭제했습니다</h2><p>Ctrl+Z로 되돌리거나 파일을 끌어다 놓으세요.</p>${B('undo', { t: '되돌리기', c: 'pri' })}</div></div>`; return; }
  if (S.mode === 'organize') { renderOrganize(d); if (same) { st.scrollTop = top; st.scrollLeft = left; } }
  else { renderViewer(d, same); }
  if (S.find && S.mode !== 'organize') repaintFind();
}
function renderStatus() {
  const d = D(), org = S.mode === 'organize', el = $('#status');
  if (S.mode === 'tools') { el.innerHTML = `${B('toolsBack', { t: '돌아가기 (Esc)' })}<span id="msg" class="sub">카드를 눌러 시작하세요</span>`; return; }
  if (!d) { el.innerHTML = `<span class="sub">모두의 PDF ${esc(S.info.version)} · 무료</span><span id="msg" class="sub">F1을 누르면 단축키를 볼 수 있습니다</span><span class="sub" id="autochk">${S.settings.checkUpdatesOnStart ? '시작할 때 새 버전 확인 켜짐' : '시작할 때 새 버전 확인 꺼짐'}</span>`; return; }
  const hints = { viewer: 'Ctrl+휠: 확대·축소', organize: '끌어서 순서 변경 · 빈 곳에서 끌면 범위 선택 · Delete 삭제', mask: '끌어서 가리기 · Delete 지우기 · 방향키 이동', sign: '보관함에서 끌어다 놓기', insert: '오른쪽에서 고르고 쪽을 클릭 · Delete 지우기 · 방향키 이동' };
  const n = vis(d).length;
  el.innerHTML = org ? `<span>${num(n)}쪽 · 선택 ${num(d.sel.size)}쪽</span><span id="msg" class="sub">${hints.organize}</span><span class="sub">크기</span><input type="range" id="tsize" min="80" max="220" value="${S.thumb}" aria-label="썸네일 크기" style="width:110px">`
    : `${B('side', { i: 'panel', tip: '왼쪽 패널 (F4)', c: S.side ? 'on' : 'ghost', pressed: S.side })}${B('prevPage', { i: 'up', tip: '이전 쪽 (PageUp)' })}<input type="text" id="pageno" inputmode="numeric" value="${curIndex(d) + 1}" aria-label="쪽 번호" data-tip="쪽 번호를 입력하고 Enter (Ctrl+G)"><span>/ ${num(n)}</span>${B('nextPage', { i: 'down', tip: '다음 쪽 (PageDown)' })}
    <span id="msg" class="sub">${hints[S.mode]}</span>${B('zoomOut', { i: 'zout', tip: '축소 (Ctrl+-)' })}${B('zoom100', { t: Math.round(S.zoom * 100) + '%', tip: '100%로 (Ctrl+0)' })}${B('zoomIn', { i: 'zin', tip: '확대 (Ctrl++)' })}
    ${B('fitW', { t: '너비 맞춤', c: S.fit === 'width' ? 'on' : 'ghost', pressed: S.fit === 'width' })}${B('fitP', { t: '쪽 맞춤', c: S.fit === 'page' ? 'on' : 'ghost', pressed: S.fit === 'page' })}`;
}
/** 오른쪽·왼쪽 패널을 먼저 그려야 너비 맞춤이 실제 남은 폭으로 계산된다 */
function render() { hideTip(); pruneToasts(); renderTitle(); renderToolbar(); renderSide(); renderInsp(); renderStage(); renderStatus(); renderUpdate(); }
function renderPanels() { renderTitle(); renderToolbar(); renderInsp(); renderStatus(); }

/* ---------- 확대·맞춤 ---------- */
function setZoom(z, at) {
  const d = D(); if (!d || S.mode === 'organize' || S.mode === 'tools') return;
  const st = $('#stage'), r = st.getBoundingClientRect(), ax = at ? at.x - r.left : st.clientWidth / 2, ay = at ? at.y - r.top : st.clientHeight / 2;
  const old = S.zoom, fx = (st.scrollLeft + ax) / st.scrollWidth, fy = (st.scrollTop + ay) / st.scrollHeight;
  S.fit = null; S.zoom = clamp(z, .25, 4); if (S.zoom === old) { renderStatus(); return; }
  resizeBoxes(d); st.scrollLeft = fx * st.scrollWidth - ax; st.scrollTop = fy * st.scrollHeight - ay; refreshActive(); renderStatus();
}
function setFit(f) { S.fit = f; const d = D(); if (!d) return; const c = curIndex(d); renderStage(); gotoPage(c, true); renderStatus(); }
function zoomKey(dir) {
  if (S.mode === 'organize') { S.thumb = clamp(dir === 0 ? 126 : S.thumb + dir * 14, 80, 220); renderStage(); renderStatus(); return; }
  if (dir === 0) setZoom(1); else setZoom(dir < 0 ? S.zoom / 1.2 : S.zoom * 1.2);
}

/* ---------- 검색 ---------- */
function openFind() {
  const d = D(); if (!d) return;
  if (S.mode === 'organize' || S.mode === 'tools') setMode('viewer');
  if (!$('#find')) {
    const f = document.createElement('div'); f.id = 'find'; f.setAttribute('role', 'search'); $('#stagewrap').append(f);
    f.innerHTML = `<div class="l"><input type="text" id="q" placeholder="본문에서 찾기" aria-label="본문 검색"><span id="qn" class="sub" aria-live="polite">0 / 0</span>${B('findPrev', { i: 'up', tip: '이전 (Shift+Enter)' })}${B('findNext', { i: 'down', tip: '다음 (Enter)' })}${B('findClose', { i: 'x', tip: '닫기 (Esc)' })}</div><div class="sub" id="qnote"></div>`;
    $('#q').oninput = debounce(e => runFind(e.target.value), 200);
  }
  S.find = S.find || { q: '', i: 0, flat: [], note: '' };
  $('#q').value = S.find.q; $('#q').focus(); $('#q').select(); paintFindBar();
}
async function runFind(q) {
  const d = D(); if (!d) return;
  S.find = { q, i: 0, flat: [], note: '' };
  if (q.trim()) {
    try {
      const r = await inv('search_text', { docId: d.id, query: q.trim() });
      S.find.flat = r.hits.flatMap(h => h.rects.map(rect => ({ pageId: h.pageId, rect })));
      const no = r.pagesWithoutText.length; S.find.note = no ? `글자가 없는 스캔 그림 ${num(no)}쪽은 검색되지 않습니다 (OCR을 먼저 실행하세요)` : '';
    } catch { /* 검색 실패는 결과 없음 */ }
  }
  paintFindBar(); repaintFind(); if (S.find.flat.length) scrollToHit();
}
function paintFindBar() {
  const f = S.find; if (!f || !$('#qn')) return;
  $('#qn').textContent = f.flat.length ? `${num(f.i + 1)} / ${num(f.flat.length)}` : '0 / 0'; $('#qnote').textContent = f.note || '';
}
function stepFind(dir) { const f = S.find; if (!f || !f.flat.length) return; f.i = (f.i + dir + f.flat.length) % f.flat.length; paintFindBar(); repaintFind(); scrollToHit(); }
function closeFind() { if (!S.find && !$('#find')) return; S.find = null; $('#find')?.remove(); repaintFind(); }

/* ---------- 모드 전환 ---------- */
function setMode(m) {
  const d = D(); if (!d) return;
  const first = S.mode !== 'organize' && S.mode !== 'tools';
  S.fitMax = m === 'mask' ? 1.2 : null;
  const view = first && S.mode !== m ? getView() : null;
  if (S.mode === 'tools') S.mode = S.prevMode || 'viewer';
  const was = S.mode; S.mode = m; S.sel = null; if (m !== 'mask') d.cands = null;
  if (m === 'organize') { closeFind(); const c = curPage(d); if (!d.sel.size && c) { d.sel = new Set([c.id]); d.focus = d.anchor = c.id; } }
  if (isPut(m) || m === 'mask') loadVault().then(() => { if (S.mode === 'sign') renderInsp(); });
  render();
  if (m !== 'organize') { if (view && was !== 'organize') { setView(view); syncCur(); } else gotoPage(curIndex(d), true); }
  $('#stage').focus({ preventScroll: true });
}
function openInViewer(id) { const d = D(); if (!d) return; const i = vis(d).findIndex(p => p.id === id); if (i < 0) return; setCur(d, id); setMode('viewer'); gotoPage(i, true); }
function gotoId(id) { const d = D(); if (!d) return; const i = vis(d).findIndex(p => p.id === id); if (i >= 0) gotoPage(i, true); }
function switchTab(id) { S.active = id; S.sel = null; closeFind(); if (S.mode === 'tools') S.mode = S.prevMode || 'viewer'; render(); }

/* ---------- 전체 화면 ---------- */
function fullscreen() { if (!D()) return; S.mode = 'viewer'; render(); document.body.classList.add('fs'); S.fitBefore = S.fit; document.documentElement.requestFullscreen?.().catch(() => {}); S.fit = 'page'; renderStage(); gotoPage(curIndex(D()), true); }
function exitFs() { document.body.classList.remove('fs'); if (document.fullscreenElement) document.exitFullscreen(); S.fit = S.fitBefore || 'width'; render(); const d = D(); if (d) gotoPage(curIndex(d), true); }

/* ---------- 파일 열기·끌어놓기 ---------- */
async function reloadSettings() { try { S.settings = await inv('settings_get'); } catch { /* 유지 */ } }
async function openFile() { if (await pickAndOpen()) { await reloadSettings(); } }
function pickThen(fn) { return async () => { if (!D()) { if (!await pickAndOpen()) return; await reloadSettings(); } fn(); }; }
let dropAt = null;
function dropPoint(x, y) {
  const d = D(); if (!d || S.mode === 'tools' || y < 96) return { mode: 'tab' };
  const el = document.elementFromPoint(x, y); if (!el) return { mode: 'tab' };
  let items = [], horiz = false;
  if (el.closest('#side')) items = $$('#sidelist [data-idx]'); else if (S.mode === 'organize' && el.closest('#stagewrap')) { items = $$('.card'); horiz = true; } else return { mode: 'tab' };
  if (!items.length) return { mode: 'insert', at: 0 };
  return { mode: 'insert', ...nearest(items, x, y, horiz) };
}
function endDrop() { listDrop.clear(); dropAt = null; $('#filedrop').style.display = 'none'; insLine(null); }
function showDrop(x, y) {
  if (dlgOpen()) { $('#filedrop').style.display = 'none'; dropAt = null; insLine(null); if (listDrop.active()) listDrop.hover(x, y); return; }
  const fd = $('#filedrop'); fd.style.display = 'block';
  dropAt = dropPoint(x, y); $('#fd-new').classList.toggle('hot', dropAt.mode === 'tab'); insLine(dropAt.line);
  $('#fd-label').textContent = dropAt.mode === 'tab' ? (D() && S.mode !== 'organize' && S.mode !== 'tools' ? '놓으면 새 탭으로 엽니다 · 합치려면 왼쪽 썸네일에 놓으세요' : '놓으면 새 탭으로 엽니다') : `놓으면 현재 문서 ${dropAt.at + 1}쪽 자리에 합칩니다`;
}
async function onDropped(p) {
  if (dlgOpen()) { endDrop(); await listDrop.add(p.paths, p.x, p.y); return; }   // 합치기 같은 목록 창이면 바로 넣는다
  const t = dropPoint(p.x, p.y); endDrop();
  const files = p.paths.filter(x => isPdfPath(x) || isImagePath(x));
  if (!files.length) { toast('PDF와 그림 파일만 열 수 있습니다'); return; }
  if (t.mode === 'insert') await insertFilesAt(files, t.at); else { await openPaths(files); await reloadSettings(); }
}

/* ---------- 오른쪽 클릭 메뉴 ---------- */
function contextFor(x, y, el) {
  const d = D(); if (!d) return false;
  const card = el.closest('.card'), th = el.closest('.sthumb');
  if (S.mode === 'organize') {
    if (card) { const id = +card.dataset.card; if (!d.sel.has(id)) { d.anchor = id; setSel([id], id); } }
    const n = d.sel.size;
    showMenu(x, y, [['크게 보기', () => openInViewer(d.focus), 'Enter', !n], null, ['오른쪽으로 회전', () => rotate(90), 'R', !n], ['왼쪽으로 회전', () => rotate(-90), 'Shift+R', !n], ['복사', copyPages, 'Ctrl+C', !n], ['붙여넣기', pastePages, 'Ctrl+V'], ['복제', dupPages, 'Ctrl+D', !n], ['선택한 쪽만 새 파일로', A.extract, '', !n], ['여기 뒤에 파일 끼워 넣기', addHere], ['여기 뒤에 빈 쪽 넣기', insertBlank], null, ['전체 선택', A.selAll, 'Ctrl+A'], ['삭제', () => delPages(), 'Delete', !n]]);
    return true;
  }
  const obj = el.closest('.obj'), ob = obj?.closest('.pbox');
  if (obj && ob && (S.mode === 'mask' || isPut())) {
    const pg = pageById(d, +ob.dataset.page), ov = pg?.overlays.find(o => o.id === +obj.dataset.obj);
    if (ov && ((S.mode === 'mask') === (ov.type === 'mask'))) {
      selectObj({ docId: d.id, pageId: pg.id, id: ov.id });
      showMenu(x, y, [['모든 쪽에 반복', everyPage], ['복제', dupObj, 'Ctrl+D'], null, ['지우기', delObj, 'Delete']]); return true;
    }
  }
  const box = th ? null : el.closest('.pbox');
  if (th || box) {
    const i = th ? +th.dataset.idx : +box.dataset.idx; const p = vis(d)[i]; if (!p) return false;
    setCur(d, p.id); syncCur();
    if (th) { S.sideFocus = true; if (!d.sel.has(p.id)) { d.anchor = p.id; setSel([p.id], p.id); } }
    const many = th && d.sel.size > 1 ? [...d.sel] : null;
    showMenu(x, y, [...(th ? [['복사', copyPages, 'Ctrl+C'], ['붙여넣기', pastePages, 'Ctrl+V'], null] : []), ['오른쪽으로 회전', () => rotate(90), 'R'], ['왼쪽으로 회전', () => rotate(-90), 'Shift+R'], [many ? `선택한 ${many.length}쪽 삭제` : '이 쪽 삭제', () => delPages(many || [p.id])], null, ['페이지 정리에서 보기', () => { d.sel = new Set([p.id]); d.focus = d.anchor = p.id; setMode('organize'); }, 'F6'], ['인쇄', dlgPrint, 'Ctrl+P']]);
    return true;
  }
  return false;
}

/* ---------- 동작 ---------- */
const A = {
  openFile, recent: async i => { const p = (S.settings.recentFiles || [])[+i]; if (p) { await openRecent(p); await reloadSettings(); } },
  clearRecent: async () => { const old = S.settings.recentFiles; S.settings.recentFiles = []; try { S.settings = await inv('settings_set', { settings: S.settings }); } catch { /* */ } render(); toast('최근 목록을 지웠습니다', '되돌리기', async () => { S.settings.recentFiles = old; try { S.settings = await inv('settings_set', { settings: S.settings }); } catch { /* */ } render(); }); },
  pickSplit: pickThen(() => dlgSplit()), pickMask: pickThen(() => setMode('mask')),
  closeTab: id => closeTab(+id), mode: setMode, undo, redo,
  toolSelect: () => { S.tool = 'select'; render(); gotoPage(curIndex(D()), true); }, toolHand: () => { S.tool = 'hand'; render(); gotoPage(curIndex(D()), true); },
  rotL: () => rotate(-90), rotR: () => rotate(90), find: openFind, findNext: () => stepFind(1), findPrev: () => stepFind(-1), findClose: closeFind,
  fullscreen, exitFs, side: () => { S.side = !S.side; render(); }, sideTab: t => { S.sideTab = t; renderSide(); syncCur(); },
  prevPage: () => gotoPage(curIndex(D()) - 1), nextPage: () => gotoPage(curIndex(D()) + 1),
  zoomIn: () => setZoom(S.zoom * 1.2), zoomOut: () => setZoom(S.zoom / 1.2), zoom100: () => setZoom(1), fitW: () => setFit('width'), fitP: () => setFit('page'), zoomKey,
  dlgMerge, dlgSplit: () => dlgSplit(), dlgImg2Pdf: () => dlgImg2Pdf(), dlgPdf2Img, print: dlgPrint, ocr: () => { if (D()) dlgOcr(); }, dlgSign, help: dlgHelp, settings: dlgSettings, toggleTheme, addText: () => { if (!D()) return; setMode('insert'); armText(); }, addMark: k => { if (!D()) return; armPlace(mk[k](), { highlight: '형광펜', date: '오늘 날짜', check: '체크 표시' }[k]); }, save: () => dlgSave(),
  moreMenu: (a, btn) => { const r = btn.getBoundingClientRect(), no = !D(); showMenu(r.right - 230, r.bottom + 4, [['그림을 PDF로…', () => dlgImg2Pdf()], ['PDF를 그림으로…', dlgPdf2Img, '', no], null, ['파일 열기…', openFile, 'Ctrl+O'], ['단축키 도움말', dlgHelp, 'F1'], ['설정…', dlgSettings]]); },
  selAll: () => setSel(vis(D()).map(p => p.id)), selNone: () => setSel([]), selOdd: () => setSel(vis(D()).filter((_, i) => i % 2 === 0).map(p => p.id)), selEven: () => setSel(vis(D()).filter((_, i) => i % 2 === 1).map(p => p.id)),
  dup: dupPages, del: () => delPages(), addHere, blank: insertBlank, reverse: reversePages,
  extract: () => { const d = D(); if (d?.sel.size) extractPages(d, [...d.sel]); },
  maskColor: setMaskColor, autoFind, wordFind, candToggle, candAll: () => candSet(true), candNone: () => candSet(false), candCancel, candApply: async () => { const n = await applyCands(D(), true); if (n) undoToast(`${num(n)}곳을 가렸습니다`); },
  everyPage, delObj, clearPage: clearPageMasks,
  tools: () => { if (S.mode === 'tools') { A.toolsBack(); return; } S.prevMode = S.mode; S.mode = 'tools'; S.sel = null; closeFind(); render(); },
  toolsBack: () => { S.mode = S.prevMode || 'viewer'; render(); const d = D(); if (d && S.mode !== 'organize') gotoPage(curIndex(d), true); },
  toolCat: c => { S.tf.cat = c; renderStage(); }, runTool, dlgOcr,
  vaultDel, vaultClear, releases: () => { S.update.open = false; renderUpdate(); dlgReleases(); },
  showUpdate: toggleUpdate, upLater, upNow, upRestart,
  nextTab: dir => { const ds = shownDocs(), d = D(); if (ds.length > 1 && d) switchTab(ds[(ds.indexOf(d) + dir + ds.length) % ds.length].id); },
  openInViewer, contextFor, copyPages, pastePages, selectText: () => { const d = D(); const b = V.boxes.get(d?.curId)?.querySelector('.tl'); if (b) getSelection().selectAllChildren(b); },
};

Object.assign(hooks, {
  render, renderPanels, renderInsp, renderStage, renderTitle, renderStatus, renderUpdate, setMode, gotoCur: () => { const d = D(); if (d) gotoPage(curIndex(d), true); }, gotoId,
  syncCur, closeFind, undo, saveDialog: (d, after) => dlgSave(d || D(), after), candToggle,
});

/* ---------- 입력 연결 ---------- */
document.addEventListener('click', e => {
  const a = e.target.closest('[data-act]');
  if (a) { e.stopPropagation(); if (!a.disabled) A[a.dataset.act]?.(a.dataset.arg, a); return; }
  const tab = e.target.closest('[data-tab]'); if (tab) { switchTab(+tab.dataset.tab); return; }
  const go = e.target.closest('[data-goto]'); if (go && go.dataset.goto !== '') { if (!(go.classList.contains('sthumb') && (e.ctrlKey || e.metaKey || e.shiftKey))) gotoPage(+go.dataset.goto); return; }
  const v = e.target.closest('[data-vault]');
  if (v && e.detail === 0) vaultActivate(v.dataset.vault);   // 키보드(Enter/Space)로 눌렀을 때
}, true);
document.addEventListener('pointerdown', e => {
  if (!e.target.closest('#menu')) { closeMenu(); S.sideFocus = !!e.target.closest('#side'); }   // 썸네일을 마지막으로 눌렀으면 쪽 단축키가 선택에 적용된다
  hideTip();
  if (!e.target.closest('#update,#upbtn') && S.update.open) { S.update.open = false; renderUpdate(); }
  if (e.button !== 0 || dlgOpen()) return;
  const v = e.target.closest('[data-vault]'); if (v) { vaultDown(e, v); return; }
  const st = e.target.closest('#stage'); if (!st || !D() || e.target.closest('button,#find')) return;
  if (S.mode === 'organize') { e.preventDefault(); st.focus({ preventScroll: true }); organizeDown(e); }
  else if (S.mode === 'viewer' && (S.tool === 'hand' || S.space)) {
    e.preventDefault(); const x = e.clientX, y = e.clientY, l = st.scrollLeft, t = st.scrollTop; st.classList.add('grabbing');
    track(ev => { st.scrollLeft = l - (ev.clientX - x); st.scrollTop = t - (ev.clientY - y); }, () => st.classList.remove('grabbing'), () => st.classList.remove('grabbing'));
  } else if (S.mode === 'mask' || isPut()) { const r = st.getBoundingClientRect(); if (e.clientX < r.left + st.clientWidth) editDown(e); }
});
document.addEventListener('dblclick', e => { const c = e.target.closest('.card'); if (c && S.mode === 'organize') openInViewer(+c.dataset.card); });
document.addEventListener('contextmenu', e => { if (e.target.closest('input,textarea')) return; e.preventDefault(); if (!dlgOpen()) contextFor(e.clientX, e.clientY, e.target); });
document.addEventListener('change', e => { if (e.target.id === 'tsize') $('#stage').focus({ preventScroll: true }); });
document.addEventListener('input', e => { if (e.target.id === 'tsize') { S.thumb = +e.target.value; renderStage(); } });
$('#fsexit').onclick = () => exitFs();
document.addEventListener('fullscreenchange', () => { if (!document.fullscreenElement && document.body.classList.contains('fs')) exitFs(); });
$('#stage').addEventListener('scroll', onScroll);
$('#stage').addEventListener('wheel', e => {
  if (!(e.ctrlKey || e.metaKey) || !D()) return; e.preventDefault();
  if (S.mode === 'organize') { S.thumb = clamp(S.thumb + (e.deltaY < 0 ? 14 : -14), 80, 220); renderStage(); renderStatus(); } else setZoom(S.zoom * (e.deltaY < 0 ? 1.1 : 1 / 1.1), { x: e.clientX, y: e.clientY });
}, { passive: false });
addEventListener('wheel', e => { if (e.ctrlKey) e.preventDefault(); }, { passive: false });
addEventListener('dragstart', e => e.preventDefault());
addEventListener('dragover', e => e.preventDefault());
addEventListener('drop', e => e.preventDefault());
let rz = null;
addEventListener('resize', () => { clearTimeout(rz); rz = setTimeout(() => { const d = D(); if (!d || dlgOpen()) return; if (S.mode === 'organize' || S.mode === 'tools') return; const c = curIndex(d); if (S.fit) { render(); gotoPage(c, true); } else { resizeBoxes(d); } }, 80); });
addEventListener('beforeunload', e => { if (shownDocs().some(isDirty)) { e.preventDefault(); e.returnValue = ''; } });

/* ---------- 시작 ---------- */
/** 파일로 시작했는데 첫 쪽이 보일 때까지 3초를 넘기면 구간별 시간을 알려 준다 */
async function reportSlowOpen(ready) {
  if (!ready) return;
  const read = await inv('uptime_ms');
  for (let i = 0; i < 300 && !document.querySelector('#stage img.pg:not([hidden])'); i++) await new Promise(r => setTimeout(r, 100));
  const shown = await inv('uptime_ms');
  if (shown <= 3000) return;
  const s = ms => (ms / 1000).toFixed(1) + '초';
  toast(`여는 데 ${s(shown)} · 화면 준비 ${s(ready)} · 파일 읽기 ${s(read - ready)} · 첫 쪽 그리기 ${s(shown - read)}`, '닫기', () => {}, 60000);
}
async function init() {
  initTips(); initModal(); initShortcuts(A);
  // 실행 인자로 받은 파일은 설정과 업데이트 초기화를 기다리지 않고 연다.
  render();
  const launch = (async () => {
    try {
      const lp = await inv('take_launch_paths');
      if (!lp.length) return;
      const ready = await inv('uptime_ms').catch(() => 0);
      if (await openPaths(lp)) reportSlowOpen(ready).catch(() => { /* 안내만 못 띄운다 */ });
    }
    finally { S.launchPending = false; render(); }
  })().catch(() => { /* 시작 경로를 읽지 못하면 시작 화면으로 돌아간다 */ });
  const sP = inv('settings_get').then(v => { S.settings = v; applyTheme(); render(); }).catch(() => { /* 기본값 */ });
  inv('app_info').then(v => { S.info = v; }).catch(() => { /* */ });
  loadVault(); loadEngines();
  await listen('files-dropped', onDropped);
  await listen('drag-hover', p => { if (!p.over) endDrop(); else if (!dlgOpen()) { $('#filedrop').style.display = 'block'; showDrop(innerWidth / 2, 60); } });
  await listen('drag-over', p => showDrop(p.x, p.y));
  await listen('open-paths', async p => { await openPaths(p.paths); await reloadSettings(); });
  await listen('capture-open', async p => {
    if (p.mode === 'add' && D()) await insertFilesAt([p.path], vis(D()).length);
    else await openPaths([p.path]);
  });
  inv('capture_ready').catch(() => { /* 캡쳐 연동만 안 된다 */ });
  await listen('doc-warning', p => { toast(p.message, null, null, 5000); });
  await listen('job-progress', onProgress);
  await listen('ocr-progress', p => { onOcrProgress(p); });
  await sP;
  await initUpdates();
  await launch;
  await reloadSettings();
  if (S.settings.checkUpdatesOnStart) setTimeout(() => checkUpdate(false), 1200);
  document.body.dataset.ready = '1';
}
init();
window.__modupdf = { S, A, openPaths };   // 시험용 접근(상태 읽기). 쓰기 경로는 없다
void errorDlg; void pageById; void pageEls; void hasGesture; void openDlg; void closeDlg; void placeVisible; void listen;
