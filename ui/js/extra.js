// 0.2.0 추가 도구: 문서 정보·권한·주석 지우기·용지 바꾸기·구역 나누기·이미지 꺼내기·PDF 겹치기·두 문서 비교·일괄 처리
import { $, $$, esc, stem, num, bytesText, baseName, isPdfPath, debounce } from './util.js';
import { S, D, hooks, vis, curIndex, shownDocs } from './state.js';
import { inv, errText } from './api.js';
import { toast, undoToast, openDlg, closeDlg, radios, val, sel1, errorDlg } from './kit.js';
import { thumbHTML, lazyThumbs } from './thumbs.js';
import { mutate, addDocState } from './docs.js';
import { quickSave, runSave, resultDlg } from './save.js';
import { runProgress } from './progress.js';
import { listDlg } from './convert.js';

const fileSafe = t => String(t).replace(/[\\/:*?"<>|\u0000-\u001f]/g, '_').trim().replace(/^\.+|\.+$/g, '').slice(0, 80);
const pdfDate = s => { const m = /^D:(\d{4})(\d{2})(\d{2})(\d{2})?(\d{2})?/.exec(s || ''); return m ? `${m[1]}-${m[2]}-${m[3]}${m[4] ? ` ${m[4]}:${m[5] || '00'}` : ''}` : (s ? esc(s) : '없음'); };
const scopeField = (d, v) => { const sel = v.filter(p => d.sel.has(p.id)); return sel1('scope', '적용할 쪽', [['all', `전체 ${num(v.length)}쪽`], ['cur', `현재 쪽 (${curIndex(d) + 1})`], ...(sel.length ? [['sel', `선택한 ${num(sel.length)}쪽`]] : [])]); };
const scopePages = (d, v) => { const s = $('#scope')?.value; return s === 'cur' ? [v[curIndex(d)]] : s === 'sel' ? v.filter(p => d.sel.has(p.id)) : v; };
const withInner = (html, inner) => html.replace(/<\/div>$/, inner + '</div>');

/* ---------- 문서 정보 보기·편집 ---------- */
export async function dlgInfo() {
  const d = D(); if (!d) return;
  let info; try { info = await inv('doc_info', { docId: d.id }); } catch (e) { errorDlg('문서 정보를 읽지 못했습니다', errText(e)); return; }
  const f = (id, label, v) => `<div class="field"><label for="${id}">${label}</label><input type="text" id="${id}" value="${esc(v)}"></div>`;
  const row = (k, v) => `<tr><td class="sub" style="padding-right:12px">${k}</td><td>${v}</td></tr>`;
  openDlg({
    title: '문서 정보',
    body: `<div class="two"><div>${f('it', '제목', info.title)}${f('ia', '작성자', info.author)}${f('is', '주제', info.subject)}${f('ik', '키워드', info.keywords)}${f('ic', '만든 프로그램', info.creator)}
    <label class="opt"><input type="checkbox" id="itn"><span><b>제목을 파일 이름으로</b><br><span class="sub">저장할 때 제목을 파일 이름으로 씁니다</span></span></label></div>
    <div><div class="sub" style="margin-bottom:4px">원본 파일에 적혀 있는 정보</div><table id="iold">${row('만든 날', pdfDate(info.creationDate))}${row('고친 날', pdfDate(info.modDate))}${row('PDF 변환 도구', esc(info.producer || '없음'))}${row('쪽 수', `${num(vis(d).length)}쪽`)}</table>
    <p class="note" style="margin-top:10px">기본 저장은 작성자·제목 같은 문서 정보를 새 파일로 옮기지 않습니다. 여기서 적은 값만 새 파일에 들어갑니다. 비워 두면 그 항목은 넣지 않습니다.</p></div></div>`,
    buttons: [{ t: '취소' }, { t: '새 파일로 저장', c: 'pri', f: async () => {
      const v = id => $(id).value.trim(), title = v('#it');
      const nameFromTitle = $('#itn').checked && fileSafe(title);
      if ($('#itn').checked && !nameFromTitle) { toast('제목을 입력해 주세요'); return false; }
      const info2 = { title, author: v('#ia'), subject: v('#is'), keywords: v('#ik'), creator: v('#ic'), creationDate: info.creationDate || '' };
      closeDlg();
      const r = await runSave(d, { name: nameFromTitle ? `${nameFromTitle}.pdf` : `${stem(d.st.name)}_정보.pdf`, extra: { stripHidden: false, info: info2 } });
      if (r) { hooks.render(); resultDlg(r, d, {}); }
    } }],
  });
}

/* ---------- 인쇄·복사 제한 ---------- */
export function dlgPerms() {
  const d = D(); if (!d) return;
  openDlg({
    title: '인쇄·복사 제한',
    body: `<div class="two"><div><label class="opt"><input type="checkbox" id="pp" checked><span><b>인쇄 허용</b></span></label><label class="opt"><input type="checkbox" id="pc"><span><b>글자 복사 허용</b></span></label><label class="opt"><input type="checkbox" id="pe"><span><b>편집 허용</b><br><span class="sub">쪽 추가·삭제, 주석, 양식 입력</span></span></label></div>
    <div><div class="field"><label for="po">권한 암호</label><input type="password" id="po" autocomplete="off"></div><div class="field"><label for="po2">권한 암호 확인</label><input type="password" id="po2" autocomplete="off"></div><div class="field"><label for="pu">열기 암호</label><input type="password" id="pu" autocomplete="off" placeholder="비우면 누구나 열 수 있음"></div>
    <p class="note warn">권한 제한은 PDF 규격을 지키는 프로그램에서만 지켜집니다. 마음먹고 풀려는 사람을 막지는 못하니, 중요한 문서의 유출 방지에는 열기 암호를 쓰세요. 권한 암호를 잊으면 제한을 바꿀 수 없고, 이 앱은 암호를 저장하지 않습니다.</p></div></div>`,
    buttons: [{ t: '취소' }, { t: '새 파일로 저장', c: 'pri', f: async () => {
      const allowPrint = $('#pp').checked, allowCopy = $('#pc').checked, allowEdit = $('#pe').checked, o = $('#po').value;
      if (allowPrint && allowCopy && allowEdit) { toast('제한할 항목을 하나 이상 풀어 주세요'); return false; }
      if (!o) { toast('권한 암호를 입력해 주세요'); return false; }
      if (o !== $('#po2').value) { toast('권한 암호 두 칸이 다릅니다'); return false; }
      const u = $('#pu').value; closeDlg();
      await quickSave(d, { stripHidden: false, permissions: { allowPrint, allowCopy, allowEdit }, password: { user: u, owner: o } }, '_권한', '권한 설정');
    } }],
  });
}

/* ---------- 주석 모두 지우기 ---------- */
export async function dlgAnnots() {
  const d = D(); if (!d) return;
  let h; try { h = await inv('inspect_hidden', { docId: d.id }); } catch (e) { errorDlg('주석을 확인하지 못했습니다', errText(e)); return; }
  if (!h.annotations) { toast('이 문서에는 지울 주석이 없습니다'); return; }
  openDlg({
    title: '주석 모두 지우기', sm: 1,
    body: `<p>주석 <b>${num(h.annotations)}개</b>를 모두 지운 새 파일을 만듭니다. 원본은 그대로 둡니다.</p><p class="sub">메모·형광펜·스탬프·링크·양식 입력 칸이 사라집니다. 이 앱에서 넣은 서명·도장·글자는 지워지지 않습니다.</p>`,
    buttons: [{ t: '취소' }, { t: '새 파일로 저장', c: 'pri', f: async () => { closeDlg(); await quickSave(d, { stripHidden: false, stripAnnotations: true }, '_주석없음', '주석 지우기'); } }],
  });
}

/* ---------- 용지 크기·배율 바꾸기 ---------- */
export function dlgResize() {
  const d = D(); if (!d) return; const v = vis(d); if (!v.length) { toast('먼저 문서를 열어 주세요'); return; }
  const papers = [['a4', 'A4 (210×297mm)'], ['a3', 'A3'], ['a5', 'A5'], ['b5', 'B5'], ['letter', 'Letter'], ['legal', 'Legal'], ['scale', '비율로 (%)']];
  openDlg({
    title: '용지 크기·배율 바꾸기',
    body: `<div class="two"><div>${sel1('rp', '용지', papers)}<div class="field" id="rsf" style="display:none"><label for="rs">비율(%)</label><input type="number" id="rs" min="10" max="400" value="70" style="width:90px"></div>${scopeField(d, v)}<p class="sub">내용은 비율을 지켜 가운데에 맞춥니다. 가로로 긴 쪽은 가로 용지가 됩니다. 새 탭에 만들고 원본은 그대로 둡니다. 링크·주석은 가져가지 않습니다.</p></div><div><div class="note" id="rsum"></div></div></div>`,
    buttons: [{ t: '취소' }, { t: '새 문서 만들기', c: 'pri', f: async () => {
      const paper = $('#rp').value, pct = +$('#rs').value || 100, pages = scopePages(d, v);
      if (paper === 'scale' && (pct < 10 || pct > 400)) { toast('비율은 10~400% 사이여야 합니다'); return false; }
      const label = paper === 'scale' ? `${pct}%` : paper.toUpperCase();
      closeDlg(); const end = runProgress('크기를 바꾸는 중', '쪽을 새 크기로 옮기는 중…', ['resize']);
      try {
        const st = await inv('resize_document', { docId: d.id, pageIds: pages.length === v.length ? null : pages.map(p => p.id), spec: { paper, scalePct: pct }, name: `${stem(d.st.name)}_${label}.pdf` });
        end(); addDocState(st, { forceDirty: true }); hooks.render(); toast(`${num(st.pages.length)}쪽 문서를 새 탭에 만들었습니다. 확인 후 저장하세요`);
      } catch (e) { end(); errorDlg('크기를 바꾸지 못했습니다', errText(e)); }
    } }],
    init: () => {
      const upd = () => { $('#rsf').style.display = $('#rp').value === 'scale' ? '' : 'none'; const n = scopePages(d, v).length; $('#rsum').textContent = `결과: ${num(n)}쪽 → ${$('#rp').value === 'scale' ? `${$('#rs').value || 100}% 크기` : $('#rp').selectedOptions[0].text}`; };
      $('#modal .c').oninput = upd; $('#modal .c').onchange = upd; upd();
    },
  });
}

/* ---------- 한 쪽을 구역별로 나누기 ---------- */
export function dlgRegions() {
  const d = D(); if (!d) return; const v = vis(d); if (!v.length) { toast('먼저 문서를 열어 주세요'); return; }
  const cur = v[curIndex(d)];
  const grid = [['2x1', '좌우 2칸 (책 펼침면)'], ['1x2', '위아래 2칸'], ['2x2', '4칸'], ['3x1', '좌우 3칸'], ['1x3', '위아래 3칸']];
  const dims = () => $('#rg').value.split('x').map(Number);
  const preview = () => {
    const [c, r] = dims(); let lines = '';
    for (let i = 1; i < c; i++) lines += `<i style="position:absolute;top:0;bottom:0;left:${i / c * 100}%;border-left:2px dashed var(--blue)"></i>`;
    for (let i = 1; i < r; i++) lines += `<i style="position:absolute;left:0;right:0;top:${i / r * 100}%;border-top:2px dashed var(--blue)"></i>`;
    $('#rv').innerHTML = `<div style="display:flex;justify-content:center">${withInner(thumbHTML(d, cur, 320, 300), lines)}</div>`; lazyThumbs($('#rv'), $('#rv'));
    const n = scopePages(d, v).length; $('#rsum').textContent = `결과: ${num(n)}쪽 → ${num(n * c * r)}쪽`;
  };
  openDlg({
    title: '한 쪽을 구역별로 나누기',
    body: `<div class="two"><div>${sel1('rg', '나누는 모양', grid)}<label class="opt"><input type="checkbox" id="rl"><span><b>오른쪽 칸부터 읽기</b><br><span class="sub">오른쪽에서 왼쪽으로 넘기는 책</span></span></label>${scopeField(d, v)}<div class="note" id="rsum"></div><p class="sub" style="margin-top:8px">보이는 영역만 나눕니다(되돌리기 가능). 자른 바깥 내용은 파일 안에 남아 있을 수 있으니, 개인정보는 "마스킹"으로 지우세요.</p></div><div><div class="sub" style="margin-bottom:4px">미리보기 · 점선이 나뉘는 곳</div><div class="preview" id="rv"></div></div></div>`,
    buttons: [{ t: '취소' }, { t: '나누기', c: 'pri', f: async () => {
      const [cols, rows] = dims(), pages = scopePages(d, v), rtl = $('#rl').checked; closeDlg();
      if (await mutate(d, 'pages_split_regions', { pageIds: pages.map(p => p.id), cols, rows, rtl })) undoToast(`${num(pages.length)}쪽을 ${num(pages.length * cols * rows)}쪽으로 나눴습니다`);
    } }],
    init: () => { $('#modal .c').oninput = preview; $('#modal .c').onchange = preview; preview(); },
  });
}

/* ---------- 포함된 이미지 꺼내기 ---------- */
export function dlgImages() {
  const d = D(); if (!d) return; const v = vis(d); if (!v.length) { toast('먼저 문서를 열어 주세요'); return; }
  let seq = 0, found = 0;
  const ids = () => { const p = scopePages(d, v); return p.length === v.length ? null : p.map(x => x.id); };
  const scan = debounce(async () => {
    const me = ++seq; $('#isum').textContent = '그림을 세는 중…'; $('#db1').disabled = true;
    try {
      const r = await inv('image_scan', { docId: d.id, pageIds: ids(), minSide: +$('#ms').value }); if (me !== seq) return; found = r.unique;
      $('#isum').innerHTML = r.count ? `그림 <b>${num(r.count)}개</b> (같은 그림을 빼면 ${num(r.unique)}개) · ${num(r.pagesWithImages)}쪽에 있음` : '꺼낼 그림이 없습니다. 글자만 있는 문서이거나 기준이 너무 큽니다.';
      $('#db1').disabled = !r.unique;
    } catch (e) { if (me === seq) { $('#isum').textContent = errText(e); } }
  }, 150);
  openDlg({
    title: '포함된 이미지 꺼내기',
    body: `<div>${scopeField(d, v)}${sel1('ms', '작은 그림', [['16', '16px 미만 건너뛰기'], ['64', '64px 미만 건너뛰기'], ['200', '200px 미만 건너뛰기']], '64')}${radios('if', [['png', 'PNG', '원본 화질 그대로'], ['jpg', 'JPG', '용량이 작음']], 'png')}<div class="note" id="isum"></div><p class="sub" style="margin-top:8px">스캔 문서는 쪽 전체가 한 장의 그림이라, 쪽마다 한 장씩 나옵니다. 같은 그림이 여러 쪽에 있으면 한 번만 저장합니다.</p></div>`,
    buttons: [{ t: '취소' }, { t: '폴더 골라 저장', c: 'pri', f: async () => {
      let dir; try { dir = await inv('pick_folder'); } catch (e) { toast(errText(e)); return false; } if (!dir) return false;
      const fmt = val('if') || 'png', pids = ids(), ms = +$('#ms').value; closeDlg(); const end = runProgress('그림을 꺼내는 중', '문서 안의 그림을 저장하는 중…', ['images']);
      try { const r = await inv('extract_images', { docId: d.id, pageIds: pids, dir, minSide: ms, format: fmt }); end(); toast(`그림 ${num(r.files.length)}개를 저장했습니다${r.duplicates ? ` (같은 그림 ${num(r.duplicates)}개 건너뜀)` : ''}`, null, null, 5000); } catch (e) { end(); errorDlg('그림을 꺼내지 못했습니다', errText(e)); }
    } }],
    init: () => { $('#modal .c').onchange = scan; scan(); },
  });
}

/* ---------- 다른 PDF 겹쳐 넣기 ---------- */
export function dlgStamp() {
  const d = D(); if (!d) return; let file = null;
  openDlg({
    title: '다른 PDF 겹쳐 넣기',
    body: `<div class="field"><label>겹칠 PDF</label><button id="sf">PDF 고르기…</button><span class="sub nm" id="sn" style="min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">고르지 않음</span></div>
    <div class="field"><label for="sp">그 PDF의 쪽</label><input type="number" id="sp" min="1" value="1" style="width:90px"></div>${radios('sw', [['over', '본문 위에 겹치기', '도장·서명 틀, 워터마크 PDF'], ['under', '본문 뒤에 깔기', '양식지·레터헤드 배경']], 'over')}${radios('sr', [['all', '모든 쪽'], ['first', '첫 쪽에만']], 'all')}
    <p class="sub">고른 PDF의 한 쪽을 이 문서의 쪽마다 같은 자리에 얹은 새 파일을 만듭니다. 원본은 그대로 둡니다. 쪽 크기가 다르면 위쪽 왼쪽 모서리 기준으로 맞습니다.</p>`,
    buttons: [{ t: '취소' }, { t: '새 파일로 저장', c: 'pri', f: async () => {
      if (!file) { toast('겹칠 PDF를 먼저 골라 주세요'); return false; }
      const stamp = { path: file, page: Math.max(1, +$('#sp').value || 1), under: val('sw') === 'under', firstOnly: val('sr') === 'first' }; closeDlg();
      await quickSave(d, { stripHidden: false, stamp }, '_겹침', 'PDF 겹치기');
    } }],
    init: () => { $('#sf').onclick = async () => { try { const ps = await inv('pick_open_files', { kind: 'pdf', multiple: false }); if (!ps.length) return; file = ps[0]; $('#sn').textContent = baseName(file); } catch (e) { toast(errText(e)); } }; },
  });
}

/* ---------- 두 문서 비교 ---------- */
export function dlgCompare() {
  const a = D(); if (!a) return; if (!vis(a).length) { toast('먼저 문서를 열어 주세요'); return; }
  const temp = [], label = { same: '같음', changed: '바뀜', added: '추가됨', removed: '삭제됨' };
  let rep = null, bId = null;
  const optionsHtml = () => [...shownDocs().filter(x => x.id !== a.id && vis(x).length).map(x => [x.id, x.st.name]), ...temp.map(t => [t.id, `${t.name} (파일)`])].map(o => `<option value="${o[0]}">${esc(o[1])}</option>`).join('');
  const tok = t => `<span class="d-${t.op}">${esc(t.t)}</span>`;
  const detail = async i => {
    const r = rep.rows[i]; $$('#crow [data-ci]').forEach(b => b.classList.toggle('on', +b.dataset.ci === i));
    $('#cdet').innerHTML = '<p class="sub">불러오는 중…</p>';
    try {
      const x = await inv('compare_detail', { a: a.id, b: bId, pageA: r.a, pageB: r.b });
      const side = (name, pg, has, toks) => `<div class="dcol"><b>${name} ${pg ? `${num(pg)}쪽` : '(이 쪽 없음)'}</b><div>${pg && !has ? '<span class="sub">글자가 없는 쪽(스캔)</span>' : toks.map(tok).join(' ')}</div></div>`;
      $('#cdet').innerHTML = `<div class="dtext">${side('A', r.a, x.hasTextA, x.textA)}${side('B', r.b, x.hasTextB, x.textB)}</div>${x.image ? `<div class="sub" style="margin:6px 0 2px"><span class="d-del">빨강</span> A에만 있음 · <span class="d-ins">초록</span> B에만 있음 · 다른 부분 ${(x.pixel * 100).toFixed(1)}%</div><img alt="두 쪽의 그림 차이" src="${x.image}" style="max-width:100%;border:1px solid var(--line)">` : ''}`;
    } catch (e) { $('#cdet').innerHTML = `<p class="note warn">${esc(errText(e))}</p>`; }
  };
  const show = () => {
    const bad = rep.changed + rep.addedPages + rep.removedPages;
    $('#cres').innerHTML = `<p class="note ${bad ? 'warn' : 'ok'}" id="csum">${bad ? `A ${num(rep.pagesA)}쪽 · B ${num(rep.pagesB)}쪽 · 바뀐 쪽 ${num(rep.changed)}, 추가된 쪽 ${num(rep.addedPages)}, 삭제된 쪽 ${num(rep.removedPages)}` : '두 문서가 같습니다'}</p>
    <div class="two" style="grid-template-columns:230px 1fr"><div class="preview" id="crow" style="max-height:340px;overflow:auto">${rep.rows.map((r, i) => `<button class="crow ${r.status}" data-ci="${i}"><span class="chip ${r.status}">${label[r.status]}</span> A ${r.a ? num(r.a) : '-'} ↔ B ${r.b ? num(r.b) : '-'}${r.added || r.removed ? `<span class="sub"> +${num(r.added)} −${num(r.removed)}</span>` : ''}</button>`).join('')}</div><div class="preview" id="cdet" style="max-height:340px;overflow:auto"><p class="sub">왼쪽에서 쪽을 누르면 자세히 보여 줍니다</p></div></div>`;
    $('#crow').onclick = e => { const b = e.target.closest('[data-ci]'); if (b) detail(+b.dataset.ci); };
    const first = rep.rows.findIndex(r => r.status !== 'same'); if (first >= 0) detail(first);
  };
  openDlg({
    title: '두 문서 비교',
    body: `<div class="field"><label>A (지금 문서)</label><b class="nm">${esc(a.st.name)}</b></div><div class="field"><label for="cb">B (비교할 문서)</label><select id="cb">${optionsHtml()}</select><button id="cf" class="ghost">파일 고르기…</button></div><div id="cres"><p class="sub">B를 고르고 "비교"를 누르세요. 열려 있는 다른 탭이나 파일을 고를 수 있습니다.</p></div>`,
    buttons: [{ t: '닫기' }, { t: '비교', c: 'pri', f: async () => {
      bId = +$('#cb').value; if (!bId) { toast('비교할 문서 B를 골라 주세요'); return false; }
      $('#cres').innerHTML = '<p class="sub">두 문서를 비교하는 중…</p>'; $('#db1').disabled = true;
      try { rep = await inv('compare_documents', { a: a.id, b: bId }); show(); } catch (e) { $('#cres').innerHTML = `<p class="note warn">${esc(errText(e))}</p>`; } finally { $('#db1').disabled = false; }
      return false;
    } }],
    onclose: () => { temp.forEach(t => inv('close_document', { docId: t.id }).catch(() => {})); },
    init: () => {
      $('#cf').onclick = async () => {
        let ps; try { ps = await inv('pick_open_files', { kind: 'pdf', multiple: false }); } catch (e) { toast(errText(e)); return; } if (!ps.length) return;
        try { const r = await inv('open_documents', { paths: ps }); if (r.failed.length) { toast(`${baseName(ps[0])}: ${r.failed[0].code === 'PASSWORD_REQUIRED' ? '암호 파일은 먼저 열어서 고르세요' : r.failed[0].message}`); return; } const st = r.opened[0]; temp.push({ id: st.id, name: baseName(ps[0]) }); $('#cb').innerHTML = optionsHtml(); $('#cb').value = String(st.id); } catch (e) { toast(errText(e)); }
      };
    },
  });
}

/* ---------- 여러 파일 일괄 처리 ---------- */
export function dlgBatch() {
  const mk = p => ({ path: p, name: baseName(p), sub: 'PDF', mini: '<span class="tbox" style="width:34px;height:48px;display:grid;place-items:center;font-size:10px;color:var(--faint)">PDF</span>' });
  const chk = (id, title, sub, extra = '') => `<label class="opt"><input type="checkbox" id="${id}"><span><b>${title}</b>${sub ? `<br><span class="sub">${sub}</span>` : ''}${extra}</span></label>`;
  const spec = () => {
    const o = { mode: 'auto', dpi: S.settings.defaultDpi || 200, jpegQuality: 85, flattenForms: $('#bf').checked, stripHidden: $('#bh').checked, stripAnnotations: $('#ba').checked, compress: 'none' };
    if ($('#bw').checked) o.watermark = { text: $('#bwt').value.trim() || '대외비', fontSizePt: 60, color: '#808080', opacity: .3, angleDeg: 45 };
    if ($('#bn').checked) o.pageNumbers = { position: 'bottom_center', format: '{n} / {total}', startAt: 1, fontSizePt: 10, color: '#000000' };
    const c = $('#bc').value; if ($('#bco').checked) o.compress = c === 'low' ? 'lossless' : c === 'mid' ? { imageDpi: 150, jpegQuality: 75 } : { imageDpi: 110, jpegQuality: 60 };
    if ($('#bp').checked) { const pw = $('#bpw').value; o.password = { user: pw, owner: pw }; }
    return { options: o, suffix: $('#bs').value, rotate: +$('#br').value || null, nameFromTitle: $('#bt').checked };
  };
  const anyOp = () => ['#bw', '#bn', '#bco', '#bh', '#ba', '#bf', '#bp'].some(s => $(s).checked) || !!$('#br').value;
  listDlg({
    title: '여러 파일 일괄 처리', ok: '처리 시작', items: [],
    options: `<div style="max-height:330px;overflow:auto;padding-right:4px">${chk('bw', '워터마크', '', `<input type="text" id="bwt" value="대외비" style="width:120px;margin-top:4px">`)}${chk('bn', '쪽 번호', '아래 가운데, 1 / 9 모양')}${chk('bco', '용량 줄이기', '', `<select id="bc" style="margin-top:4px"><option value="low">글자 유지 (권장)</option><option value="mid">그림으로 150 dpi</option><option value="high">그림으로 110 dpi</option></select>`)}${chk('bh', '숨은 요소 제거', '작성자·첨부파일·주석')}${chk('ba', '주석 모두 지우기', '')}${chk('bf', '양식 평면화', '')}${chk('bp', '열기 암호 설정', '', `<input type="password" id="bpw" autocomplete="off" style="width:120px;margin-top:4px">`)}<div class="field"><label for="br">회전</label><select id="br"><option value="">그대로</option><option value="90">시계 방향 90°</option><option value="180">180°</option><option value="270">반시계 90°</option></select></div></div>
    <div class="field"><label for="bs">이름 뒤에</label><input type="text" id="bs" value="_일괄"></div>${chk('bt', '제목으로 이름 짓기', '문서 제목이 있으면 그 이름으로')}<div class="note" id="sum"></div>`,
    accept: isPdfPath, hint: 'PDF 파일만 넣을 수 있습니다',
    add: async given => { let ps = given; if (!ps) try { ps = await inv('pick_open_files', { kind: 'pdf', multiple: true }); } catch (e) { toast(errText(e)); return []; } return ps.map(mk); },
    update: its => { $('#sum').textContent = its.length ? `결과: 파일 ${num(its.length)}개를 폴더에 새 파일로 저장 · 원본은 그대로` : '아래 "파일 추가"로 PDF를 넣어 주세요'; $('#db1').disabled = !its.length || !anyOp() || ($('#bp').checked && !$('#bpw').value); },
    done: async its => {
      if ($('#bp').checked && !$('#bpw').value) { toast('열기 암호를 입력해 주세요'); return false; }
      let dir; try { dir = await inv('pick_folder'); } catch (e) { toast(errText(e)); return false; } if (!dir) return false;
      const sp = spec(); closeDlg(); const end = runProgress('일괄 처리 중', '파일을 처리하는 중…', ['batch'], { useLabel: true });
      try {
        const r = await inv('batch_run', { paths: its.map(x => x.path), dir, spec: sp }); end();
        const ok = r.filter(x => x.ok).length, bad = r.length - ok;
        openDlg({ title: '일괄 처리 완료', body: `<p><b>${num(ok)}개 완료</b>${bad ? `, <span style="color:var(--red)">${num(bad)}개 실패</span>` : ''}</p><div class="preview" style="max-height:300px;overflow:auto">${r.map(x => `<div class="out"><span class="nm"><b>${x.ok ? '✓' : '✕'} ${esc(baseName(x.path))}</b><br><span class="sub">${x.ok ? `${num(x.pages)}쪽 · ${bytesText(x.bytesIn)} → ${bytesText(x.bytesOut)}${x.warnings.length ? ` · ${esc(x.warnings[0])}` : ''}` : esc(x.error)}</span></span></div>`).join('')}</div>`, buttons: [{ t: '확인', c: 'pri' }] });
      } catch (e) { end(); errorDlg('일괄 처리를 하지 못했습니다', errText(e)); }
    },
  });
}
