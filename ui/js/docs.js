// 문서 열기·닫기와 쪽 편집(모두 Rust 세션에 요청하고, 돌려받은 상태로 화면을 갱신한다)
import { $, esc, baseName, isImagePath, isPdfPath, stem } from './util.js';
import { S, D, hooks, makeDoc, setDocState, vis, docById, setCur, isDirty } from './state.js';
import { inv, errText } from './api.js';
import { toast, undoToast, openDlg, closeDlg, errorDlg } from './kit.js';
import { clearTextCache } from './viewer.js';
import { openFailDlg } from './diag.js';
import { placeVisible, mk } from './edit.js';

/* ---------- 열기 ---------- */
export function addDocState(st, o = {}) {
  const d = makeDoc(st, o);
  S.docs.push(d);
  if (!o.hidden) { S.active = d.id; S.sel = null; if (S.mode === 'tools') S.mode = 'viewer'; hooks.closeFind?.(); }
  return d;
}
function askPassword(path, wrong) {
  return new Promise(res => {
    let done = false; const fin = v => { if (!done) { done = true; res(v); } };
    openDlg({
      title: '암호가 필요한 파일', sm: 1,
      body: `<p><b>${esc(baseName(path))}</b></p><p class="sub">${wrong ? '암호가 맞지 않습니다. 다시 입력해 주세요.' : '이 파일은 암호로 잠겨 있습니다. 암호는 저장하지 않습니다.'}</p><div class="field"><label for="pw">암호</label><input type="password" id="pw" autocomplete="off" autofocus></div>`,
      buttons: [{ t: '건너뛰기', f: () => { fin(null); closeDlg(); } }, { t: '열기', c: 'pri', f: () => { const v = $('#pw').value; if (!v) { $('#pw').focus(); return; } fin(v); closeDlg(); } }],
      onclose: () => fin(null),
    });
  });
}
/** 경로 목록을 연다. 그림 파일은 한 장짜리 문서로, 암호 파일은 암호를 물어 다시 시도 */
export async function openPaths(paths) {
  if (!paths.length) return 0;
  S.opening++;
  hooks.renderStage();
  try {
    const pdfs = paths.filter(p => !isImagePath(p)), imgs = paths.filter(isImagePath);
    let opened = 0;
    if (pdfs.length) opened += await openPdfs(pdfs, {});
    for (const p of imgs) {
      try { const st = await inv('images_to_document', { paths: [p], pageSize: 'fit', marginPt: 0, name: stem(baseName(p)) + '.pdf' }); addDocState(st); opened++; } catch (e) { toast(`${baseName(p)}: ${errText(e)}`); }
    }
    if (opened) S.mode = 'viewer';
    return opened;
  } finally {
    S.opening--;
    hooks.render();
  }
}
async function openPdfs(paths, passwords) {
  let r;
  try { r = await inv('open_documents', { paths, passwords }); } catch (e) { errorDlg('파일을 열지 못했습니다', errText(e)); return 0; }
  let n = 0;
  for (const st of r.opened) { addDocState(st); n++; }
  const failed = [];
  for (const f of r.failed) {
    if (f.code === 'PASSWORD_REQUIRED' || f.code === 'PASSWORD_WRONG') {
      const pw = await askPassword(f.path, f.code === 'PASSWORD_WRONG');
      if (pw) n += await openPdfs([f.path], { ...passwords, [f.path]: pw });
    } else failed.push(f);
  }
  if (failed.length) openFailDlg(failed);   // 이유와 진단을 보여 주고 복사할 수 있게 한다(토스트로 지나가지 않음)
  return n;
}
export async function pickAndOpen() {
  let paths; try { paths = await inv('pick_open_files', { kind: 'any', multiple: true }); } catch (e) { toast(errText(e)); return 0; }
  if (!paths.length) return 0;
  return openPaths(paths);
}
export async function openRecent(path) {
  try { await inv('allow_recent', { path }); } catch (e) { toast('최근 파일을 다시 열 수 없습니다. 파일 열기로 골라 주세요'); return; }
  return openPaths([path]);
}

/* ---------- 닫기 ---------- */
export function closeTab(id) {
  const d = docById(+id); if (!d) return;
  const go = async () => {
    const shown = S.docs.filter(x => !x.hidden), i = shown.indexOf(d);
    S.docs = S.docs.filter(x => x !== d); clearTextCache(d.id);
    try { await inv('close_document', { docId: d.id }); } catch { /* 이미 없음 */ }
    if (S.active === d.id) { const rest = S.docs.filter(x => !x.hidden); S.active = rest[Math.min(i, rest.length - 1)]?.id ?? null; S.sel = null; hooks.closeFind?.(); }
    hooks.render();
  };
  if (!isDirty(d)) { go(); return; }
  openDlg({
    title: '저장하지 않고 닫을까요?', sm: 1, body: `<p><b>${esc(d.name || d.st.name)}</b>의 바뀐 내용이 저장되지 않았습니다.</p>`,
    buttons: [{ t: '취소' }, { t: '저장 안 함', c: 'danger', f: () => { closeDlg(); go(); } }, { t: '저장', c: 'pri', f: () => { closeDlg(); S.active = d.id; hooks.render(); hooks.saveDialog(d, go); } }],
  });
}

/* ---------- 공통 변경 ---------- */
export async function mutate(d, cmd, args, o = {}) {
  let r;
  try { r = await inv(cmd, { docId: d.id, ...args }); } catch (e) { toast(errText(e), null, null, 5000); await refresh(d, true); return null; }
  const st = r && r.doc ? r.doc : r;
  const ocrSig = x => x.pages.map(p => (p.hasOcr ? 1 : 0)).join('');
  const hadOcr = ocrSig(d.st);
  setDocState(d, st);
  if (ocrSig(d.st) !== hadOcr) clearTextCache(d.id);   // 글자 층이 생기거나(적용) 사라지면(되돌리기) 글자 선택층을 다시 읽는다
  if (!o.keepCands) d.cands = null;
  if (!o.quiet) hooks.render();
  return r;
}
export async function refresh(d, render) {
  try { setDocState(d, await inv('get_document', { docId: d.id })); } catch { /* 닫힘 */ }
  if (render) hooks.render();
}
export async function undo() { return stepHistory('undo'); }
export async function redo() { return stepHistory('redo'); }
async function stepHistory(cmd) {
  const d = D(); if (!d) return;
  if (!(cmd === 'undo' ? d.st.canUndo : d.st.canRedo)) { toast(cmd === 'undo' ? '되돌릴 작업이 없습니다' : '다시 실행할 작업이 없습니다'); return; }
  S.sel = null;
  await mutate(d, cmd, {});
}

/* ---------- 쪽 편집 ---------- */
export const targets = d => (S.mode === 'organize' || (S.sideFocus && d.sel.size) ? vis(d).filter(p => d.sel.has(p.id)) : [vis(d)[Math.max(0, vis(d).findIndex(p => p.id === d.curId))]].filter(Boolean));
export async function rotate(delta) {
  const d = D(); if (!d) return; const t = targets(d);
  if (!t.length) { toast('회전할 쪽을 선택해 주세요'); return; }
  await mutate(d, 'pages_rotate', { pageIds: t.map(p => p.id), delta });
  if (S.mode !== 'organize') hooks.gotoCur();
}
export async function delPages(ids) {
  const d = D(); if (!d) return;
  const t = ids ? vis(d).filter(p => ids.includes(p.id)) : targets(d); if (!t.length) return;
  const v = vis(d), first = v.indexOf(t[0]), set = new Set(t.map(p => p.id));
  const rest = v.filter(p => !set.has(p.id));
  const nx = rest[Math.min(first, rest.length - 1)];
  d.lastIdx = Math.min(first, Math.max(0, rest.length - 1));
  if (!await mutate(d, 'pages_set_deleted', { pageIds: [...set], deleted: true })) return;
  d.sel = new Set(nx ? [nx.id] : []); d.focus = d.anchor = nx?.id ?? null;
  if (nx) setCur(d, nx.id);
  hooks.render(); undoToast(`${set.size}쪽을 삭제했습니다`);
}
export async function dupPages() {
  const d = D(); if (!d) return; const t = targets(d); if (!t.length) return;
  const r = await mutate(d, 'pages_duplicate', { pageIds: t.map(p => p.id) }); if (!r) return;
  d.sel = new Set(r.newPageIds); d.focus = r.newPageIds.at(-1) ?? null; hooks.render(); undoToast(`${r.newPageIds.length}쪽을 복제했습니다`);
}
/** 선택한 쪽을 복사(선택이 없으면 false) */
export async function copyPages() {
  const d = D(); if (!d) return false; const ids = vis(d).filter(p => d.sel.has(p.id)).map(p => p.id); if (!ids.length) return false;
  try { const r = await inv('pages_copy', { docId: d.id, pageIds: ids }); toast(`${r.count}쪽을 복사했습니다 · 붙여 넣을 곳에서 Ctrl+V`); } catch (e) { toast(errText(e)); }
  return true;
}
const pasteAt = d => { const v = vis(d), last = v.reduce((a, p, i) => (d.sel.has(p.id) ? i : a), -1); return last < 0 ? v.length : last + 1; };
/** 클립보드에 그림이 있으면 붙이고 true. asPage면 새 쪽(문서가 없으면 새 문서), 아니면 보고 있는 쪽 위에 올린다 */
export async function pasteImage(asPage) {
  const d = D();
  let r; try { r = await inv('clipboard_image', { asPage: asPage || !d }); } catch (e) { toast(errText(e)); return true; }
  if (!r) return false;
  if (r.image) {
    const { imageId, wPx, hPx } = r.image;
    hooks.setMode('insert');
    // 화면 그림의 원래 크기(96dpi)로, 쪽의 80%를 넘지 않게
    await placeVisible(p => { const w = Math.min(.8, wPx * .75 / p.wPt, .8 * (p.hPt / p.wPt) * (wPx / hPx)); return mk.image(imageId, wPx, hPx, 'image', w)(p); });
    toast('그림을 쪽 위에 붙였습니다. 끌어서 옮기고 모서리로 크기를 바꿉니다');
    return true;
  }
  if (!d) { addDocState(r.doc); S.mode = 'viewer'; hooks.render(); toast('붙여 넣은 그림으로 새 문서를 만들었습니다'); return true; }
  const at = pasteAt(d), v = vis(d);
  const added = await mutate(d, 'pages_insert_from_doc', { beforePageId: v[at]?.id ?? null, fromDocId: r.doc.id }, { quiet: true });
  await inv('close_document', { docId: r.doc.id }).catch(() => {});
  if (!added) return true;
  d.sel = new Set(added.newPageIds); d.focus = d.anchor = added.newPageIds[0]; setCur(d, added.newPageIds[0]);
  hooks.render(); if (S.mode !== 'organize') hooks.gotoCur();
  undoToast(`${at + 1}쪽 위치에 그림을 붙여 넣었습니다`);
  return true;
}
/** 선택한 쪽 뒤에, 선택이 없으면 맨 뒤에 붙여 넣는다 */
export async function pastePages() {
  if (await pasteImage(true)) return;
  const d = D(); if (!d) return; const at = pasteAt(d), v = vis(d);
  const r = await mutate(d, 'pages_paste', { beforePageId: v[at]?.id ?? null }, { quiet: true }); if (!r) return;
  d.sel = new Set(r.newPageIds); d.focus = d.anchor = r.newPageIds[0]; setCur(d, r.newPageIds[0]);
  if (S.side && S.mode === 'viewer') S.sideFocus = true;   // 붙인 쪽이 골라진 상태라 바로 Delete·Ctrl+C가 된다
  hooks.render(); if (S.mode !== 'organize') hooks.gotoCur();
  undoToast(`${at + 1}쪽 위치에 ${r.newPageIds.length}쪽을 붙여 넣었습니다`);
}
/** 선택한 쪽들을 화면 순서 인덱스 at 앞으로 옮긴다 */
export async function movePages(ids, at) {
  const d = D(); if (!d) return; const v = vis(d), set = new Set(ids);
  const rest = v.filter(p => !set.has(p.id));
  const before = v.slice(0, at).filter(p => !set.has(p.id)).length;
  const moving = v.filter(p => set.has(p.id)), next = rest.slice(); next.splice(before, 0, ...moving);
  if (next.every((p, i) => p === v[i])) return;
  const beforeId = rest[before]?.id ?? null;
  if (!await mutate(d, 'pages_move', { pageIds: moving.map(p => p.id), beforePageId: beforeId })) return;
  undoToast(`${moving.length}쪽을 옮겼습니다`);
}
export async function insertBlank() {
  const d = D(); if (!d) return; const v = vis(d);
  const idx = v.map((p, i) => (d.sel.has(p.id) ? i : -1)).filter(i => i >= 0), at = idx.length ? Math.max(...idx) + 1 : v.length;
  const like = v[Math.max(0, (idx.at(-1) ?? v.length - 1))]?.id;
  const r = await mutate(d, 'pages_insert_blank', { beforePageId: v[at]?.id ?? null, count: 1, size: 'same', likePageId: like ?? null }); if (!r) return;
  d.sel = new Set(r.newPageIds); d.focus = d.anchor = r.newPageIds[0]; hooks.render();
}
export async function reversePages() {
  const d = D(); if (!d) return;
  if (await mutate(d, 'pages_reverse', {})) undoToast('순서를 거꾸로 바꿨습니다');
}
/** 파일을 이 위치에 합친다. 그림 파일은 임시 문서로 만든 뒤 쪽만 가져온다 */
export async function insertFilesAt(paths, at) {
  const d = D(); if (!d) return; const v = vis(d);
  const beforeId = v[at]?.id ?? null;
  const pdfs = paths.filter(p => !isImagePath(p)), imgs = paths.filter(isImagePath);
  let added = [], before = beforeId;
  if (pdfs.length) {
    const r = await mutate(d, 'pages_insert_files', { beforePageId: before, paths: pdfs }, { quiet: true });
    if (r) { added.push(...r.newPageIds); (r.failed || []).forEach(f => toast(`${baseName(f.path)}: ${f.message}`, null, null, 5000)); }
  }
  for (const p of imgs) {
    try {
      const tmp = await inv('images_to_document', { paths: [p], pageSize: 'fit', marginPt: 0, name: baseName(p) });
      const r = await mutate(d, 'pages_insert_from_doc', { beforePageId: before, fromDocId: tmp.id }, { quiet: true });
      await inv('close_document', { docId: tmp.id }).catch(() => {});
      if (r) added.push(...r.newPageIds);
    } catch (e) { toast(`${baseName(p)}: ${errText(e)}`); }
  }
  if (!added.length) { toast('합칠 수 있는 PDF·그림 파일이 없습니다'); return; }
  d.sel = new Set(added); d.focus = added[0]; d.anchor = added[0];
  const i = vis(d).findIndex(p => p.id === added[0]); if (i >= 0) setCur(d, added[0]);
  hooks.render(); if (S.mode !== 'organize') hooks.gotoCur();
  undoToast(`${i + 1}쪽 위치에 ${added.length}쪽을 합쳤습니다`);
}
export async function addHere() {
  const d = D(); if (!d) return;
  let paths; try { paths = await inv('pick_open_files', { kind: 'any', multiple: true }); } catch (e) { toast(errText(e)); return; }
  if (!paths.length) return;
  const v = vis(d), idx = v.map((p, i) => (d.sel.has(p.id) ? i : -1)).filter(i => i >= 0);
  await insertFilesAt(paths, idx.length ? Math.max(...idx) + 1 : v.length);
}
