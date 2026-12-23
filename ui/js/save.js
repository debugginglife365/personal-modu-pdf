// 저장: 옵션 -> 저장 위치(OS 대화상자) -> 진행 -> 결과(글자 재추출 검사)
import { $, $$, esc, stem, num, bytesText, baseName } from './util.js';
import { S, D, hooks, vis, maskCount } from './state.js';
import { inv, errText } from './api.js';
import { toast, openDlg, closeDlg, errorDlg } from './kit.js';
import { thumbHTML, lazyThumbs } from './thumbs.js';
import { applyCands } from './mask.js';
import { refresh } from './docs.js';
import { CARRY } from './sign.js';

import { runProgress } from './progress.js';

function baseOptions(d, extra = {}) {
  return { mode: 'auto', dpi: S.settings.defaultDpi || 200, jpegQuality: 85, flattenForms: false, stripHidden: true, watermark: d.pend.wm, pageNumbers: d.pend.pnum, compress: 'none', password: null, ...extra };
}

/** 저장을 실행한다. 성공하면 SaveResult, 실패·취소는 null */
export async function runSave(d, { name, extra = {}, pageIds = null, title = '저장하는 중', label = '파일을 만드는 중…' }) {
  let path;
  try { path = await inv('pick_save_path', { suggestedName: name, ext: 'pdf' }); } catch (e) { errorDlg('저장하지 못했습니다', errText(e)); return null; }
  if (!path) return null;
  const masks = maskCount(d);
  const end = runProgress(title, label, ['save']);
  const t = setTimeout(() => { if (masks && $('#ps')) $('#ps').textContent = '남은 글자를 검사하는 중…'; }, 600);
  try {
    const r = await inv('save_document', { docId: d.id, path, options: baseOptions(d, extra), pageIds });
    clearTimeout(t); end();
    if (!pageIds) { d.forceDirty = false; await refresh(d); }
    return r;
  } catch (e) {
    clearTimeout(t); end();
    errorDlg('저장하지 못했습니다', errText(e), e.code === 'WOULD_OVERWRITE_SOURCE' ? '원본과 다른 이름이나 다른 폴더로 저장해 주세요.' : null);
    return null;
  }
}
function sizeChange(a, b) {
  const p = Math.round(Math.abs(a - b) / a * 100);
  return `${bytesText(a)} → ${bytesText(b)}${p ? ` (${p}% ${b < a ? '감소' : '증가'})` : ' (변화 거의 없음)'}`;
}
export function resultDlg(r, d, o = {}) {
  const v = r.verify, bad = v && (!v.ok || v.charsFound > 0 || v.secretsFound > 0);
  const marked = vis(d).filter(p => p.overlays.some(x => x.type === 'mask'));
  openDlg({
    title: v ? (bad ? '저장 완료 · 검증에서 문제가 발견되었습니다' : '저장 완료 · 검증 결과') : '저장 완료', sm: 1,
    body: `<p><b>${esc(baseName(r.path))}</b></p>${v ? (bad ? `<div class="note warn" id="verify"><b>검증 실패</b><br>저장한 파일에서 글자 ${num(v.charsFound)}자가 다시 뽑혔습니다. 이 파일을 다른 사람에게 주지 마세요.</div>` : `<div class="note ok" id="verify"><b>검증 통과</b><br>가린 영역 ${num(maskCount(d))}곳 · 남은 글자 ${num(v.charsFound)}개<br>결과 파일에서 다시 뽑은 글자: ${num(v.charsFound)}자 (${num(v.pagesChecked)}쪽 검사)</div>`) : ''}
    <ul><li>${num(r.pages)}쪽 저장 · ${o.compressed && r.originalBytes ? sizeChange(r.originalBytes, r.bytes) : bytesText(r.bytes)}</li>${o.stripped ? '<li>작성자·첨부파일·주석 삭제</li>' : ''}<li>원본 파일은 그대로</li>${(r.warnings || []).map(w => `<li>${esc(w)}</li>`).join('')}</ul>
    ${v ? `<p class="sub">자동 검사는 글자가 남았는지만 확인합니다. 빠뜨린 곳이 없는지 눈으로 한 번 더 보세요.</p><div class="row" style="justify-content:flex-start">${marked.map(p => `<button class="ghost" data-chk="${p.id}" style="flex:none" aria-label="${vis(d).indexOf(p) + 1}쪽 보기">${thumbHTML(d, p, 80, 113)}</button>`).join('')}</div>` : ''}`,
    buttons: [{ t: '확인', c: 'pri' }],
    init: () => { lazyThumbs($('#modal'), $('#modal .c')); $$('[data-chk]').forEach(b => { b.onclick = () => { closeDlg(); hooks.setMode('viewer'); hooks.gotoId(+b.dataset.chk); }; }); },
  });
}
/** 도구에서 한 번에 새 파일로 저장(압축·암호·숨은 요소 제거 등) */
export async function quickSave(d, extra, suffix, label) {
  const r = await runSave(d, { name: `${stem(d.st.name)}${suffix}.pdf`, extra, label });
  if (r) { hooks.render(); resultDlg(r, d, { stripped: extra.stripHidden, compressed: !!extra.compress }); }
  return r;
}

export function dlgSave(d = D(), after) {
  if (!d) return;
  const v = vis(d); if (!v.length) { toast('저장할 쪽이 없습니다'); return; }
  const masks = maskCount(d), pending = d.cands ? d.cands.on.size : 0, signs = v.reduce((a, p) => a + p.overlays.filter(o => o.type === 'image' || o.type === 'text').length, 0);
  const pend = [d.pend.wm ? `워터마크 “${esc(d.pend.wm.text)}”` : '', d.pend.pnum ? '쪽 번호' : ''].filter(Boolean);
  const run = async mask => {
    const nm = $('#nm').value.trim() || '문서.pdf', meta = $('#meta').checked;
    closeDlg();
    if (mask) await applyCands(d, true);
    const r = await runSave(d, { name: /\.pdf$/i.test(nm) ? nm : nm + '.pdf', extra: { stripHidden: meta } });
    if (!r) return;
    hooks.render();
    if (after) { after(); return; }
    resultDlg(r, d, { stripped: meta });
  };
  openDlg({
    title: '새 파일로 저장',
    body: `<div class="two"><div><div class="field"><label for="nm">파일 이름</label><input type="text" id="nm" autofocus value="${esc(stem(d.st.name))}_편집.pdf"><button class="ghost" id="ntt" style="display:none;flex:none">제목으로</button></div>
    <label class="opt"><input type="checkbox" id="meta" checked><span><b>숨은 요소 제거</b><br><span class="sub">작성자, 첨부파일, 주석</span></span></label><p class="sub">저장 위치는 다음 화면에서 고릅니다. 원본 파일은 바꾸지 않습니다.</p>${signs ? `<p class="note">${CARRY}</p>` : ''}
    ${pend.length ? `<p class="note">저장할 때 함께 넣습니다: ${pend.join(', ')}</p>` : ''}</div>
    <div>${masks ? `<div class="note warn" id="rasterNote"><b>문서 전체를 이미지화합니다</b><br>가림 ${num(masks)}곳이 있어 모든 쪽을 그림으로 다시 만듭니다. 가린 글자는 완전히 없어지고, 저장한 파일에서는 글자 검색·복사가 되지 않으며 용량이 늘 수 있습니다.</div>` : ''}
    ${pending ? `<p class="note warn" id="pendnote">찾은 개인정보 ${num(pending)}곳을 아직 가리지 않았습니다. "가리고 저장"을 누르면 가린 뒤 저장합니다.</p>` : ''}
    <div class="preview" style="height:${masks ? 220 : 300}px;margin-top:8px"><div class="sub">결과 미리보기 · ${num(v.length)}쪽${signs ? ` · 서명·도장·글자 ${num(signs)}개` : ''}</div><div class="row" style="margin-top:6px">${v.map(p => `<div style="flex:none">${thumbHTML(d, p, 66, 94)}</div>`).join('')}</div></div></div></div>`,
    buttons: [{ t: '취소' }, ...(pending ? [{ t: '가리지 않고 저장', f: () => run(false) }, { t: '가리고 저장 (이미지화)', c: 'pri', f: () => run(true) }] : [{ t: masks ? '이미지화해서 저장' : '저장', c: 'pri', f: () => run(false) }])],
    init: () => {
      lazyThumbs($('#modal'), $('#modal .preview'));
      // 문서에 제목이 적혀 있으면 그 제목으로 이름을 지을 수 있게 한다
      inv('title_file_name', { docId: d.id }).then(n => { const b = $('#ntt'); if (n && b) { b.style.display = ''; b.dataset.tip = n; b.onclick = () => { $('#nm').value = n; $('#nm').focus(); }; } }).catch(() => {});
    },
  });
}
/** 선택한 쪽만 새 파일로(쪽 추출) */
export async function extractPages(d, ids) {
  const r = await runSave(d, { name: `${stem(d.st.name)}_추출.pdf`, pageIds: ids, extra: { stripHidden: true } });
  if (r) resultDlg(r, d, {});
}
