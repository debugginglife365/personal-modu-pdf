// MS Office 변환(Word·PowerPoint)과 표 → Excel
import { $, $$, esc, num, stem, baseName } from './util.js';
import { S, D, vis, curIndex } from './state.js';
import { inv, errText } from './api.js';
import { openDlg, closeDlg, errorDlg, toast } from './kit.js';
import { runProgress } from './progress.js';
import { openPaths } from './docs.js';

async function run(title, label, work, done) {
  const end = runProgress(title, label, []);
  try { const r = await work(); end(); done(r); } catch (e) { end(); errorDlg('바꾸지 못했습니다', errText(e)); }
}
const savePath = (name, ext) => inv('pick_save_path', { suggestedName: `${name}.${ext}`, ext }).catch(e => { toast(errText(e)); return null; });

export async function officeToPdf() {
  let input; try { [input] = await inv('pick_open_files', { kind: 'office', multiple: false }); } catch (e) { toast(errText(e)); return; }
  if (!input) return;
  const path = await savePath(stem(baseName(input)), 'pdf'); if (!path) return;
  await run('PDF로 바꾸는 중', 'MS Office를 여는 중입니다. 잠시 걸립니다…', () => inv('office_to_pdf', { input, path }),
    () => openDlg({ title: '변환 완료', sm: 1, body: `<p><b>${esc(baseName(path))}</b>을 만들었습니다.</p>`, buttons: [{ t: '닫기' }, { t: '열기', c: 'pri', f: async () => { closeDlg(); await openPaths([path]); } }] }));
}

export async function pdfToOffice(ext) {
  const d = D(); if (!d) return;
  const path = await savePath(stem(d.st.name), ext); if (!path) return;
  const word = ext === 'docx';
  await run(word ? 'Word로 바꾸는 중' : 'PowerPoint로 바꾸는 중', word ? 'MS Word가 PDF를 변환합니다. 쪽이 많으면 오래 걸립니다…' : '쪽을 그림으로 만들어 넣는 중…',
    () => inv(word ? 'doc_to_docx' : 'doc_to_pptx', { docId: d.id, path }), () => toast(`${baseName(path)}을 저장했습니다`));
}

/* ---------- 표 → Excel ---------- */
const tableHTML = t => {
  const rows = Array.from({ length: t.nRows }, () => []);
  for (const c of t.cells) rows[c.r].push(`<td rowspan="${c.rs}" colspan="${c.cs}">${esc(c.text)}</td>`);
  return `<table>${rows.map(r => `<tr>${r.join('')}</tr>`).join('')}</table>`;
};

export async function dlgTable() {
  const d = D(); if (!d) return; const v = vis(d); if (!v.length) return;
  const at = curIndex(d), page = v[at];
  let src; try { src = await inv('table_image', { docId: d.id, pageId: page.id }); } catch (e) { errorDlg('쪽을 그리지 못했습니다', errText(e)); return; }
  let region = null, cols = null, tables = null, drag = null, seq = 0;

  const paint = () => {
    const sel = $('#tsel'); if (!sel) return;
    $$('#tsel .box,#tsel .col').forEach(e => e.remove());
    const add = (cls, css) => { const e = document.createElement('div'); e.className = cls; e.style.cssText = css; sel.append(e); };
    if (region) add('box', `left:${region.x * 100}%;top:${region.y * 100}%;width:${region.w * 100}%;height:${region.h * 100}%`);
    if (region && tables) for (const x of tables[0].cols.slice(1, -1)) add('col', `left:${x * 100}%;top:${region.y * 100}%;height:${region.h * 100}%`);
  };
  const extract = async () => {
    const me = ++seq; tables = null; $('#db1').disabled = true; paint();
    if (!region) return;
    const ids = $('#tall').checked ? v.slice(at).map(p => p.id) : [page.id];
    try {
      const r = await inv('table_extract', { docId: d.id, pageIds: ids, region, cols });
      if (me !== seq || !$('#tout')) return;
      tables = r;
      const n = r.reduce((a, t) => a + t.nRows, 0);
      $('#tinfo').textContent = `${num(n)}행 × ${num(r[0].cols.length - 1)}열${ids.length > 1 ? ` · ${num(ids.length)}쪽` : ''}${n > 200 ? ' · 앞부분만 표시' : ''}`;
      let left = 200;
      $('#tout').innerHTML = r.map(t => { if (left <= 0) return ''; const cut = Math.min(t.nRows, left); left -= cut; return tableHTML({ ...t, nRows: cut, cells: t.cells.filter(c => c.r < cut).map(c => ({ ...c, rs: Math.min(c.rs, cut - c.r) })) }); }).join('');
      $('#db1').disabled = false; paint();
    } catch (e) { if (me === seq && $('#tout')) { $('#tinfo').textContent = ''; $('#tout').innerHTML = `<p class="note warn">${esc(errText(e))}</p>`; } }
  };

  openDlg({
    title: `표 → Excel (${num(at + 1)}쪽)`,
    body: `<p class="sub">왼쪽에서 표 둘레를 끌어 고르세요. 열이 틀리면 표 안을 <b>클릭</b>해 점선(열 경계)을 넣고, 점선을 클릭하면 지웁니다.</p>
<div style="display:flex;gap:14px;align-items:center;margin-bottom:8px"><label><input type="checkbox" id="tall"> 이 쪽부터 끝까지 같은 영역을 이어 붙이기</label><button id="tauto">열 자동으로</button><span class="sub" id="tinfo"></span></div>
<div class="tbl"><div class="tsel" id="tsel"><img alt="쪽" src="${src}"></div><div class="tout" id="tout"><p class="sub">미리보기가 여기에 나옵니다.</p></div></div>`,
    buttons: [{ t: '닫기' }, { t: 'Excel로 저장', c: 'pri', f: async () => {
      if (!tables) return;
      const out = tables, path = await savePath(stem(d.st.name), 'xlsx'); if (!path) return;
      try { await inv('table_save', { tables: out, path }); closeDlg(); toast(`${baseName(path)}을 저장했습니다`); } catch (e) { toast(errText(e)); }
    } }],
    init: () => {
      $('#modal .dlg').classList.add('wide'); $('#db1').disabled = true;
      const sel = $('#tsel'), at01 = e => { const b = sel.getBoundingClientRect(); return { x: Math.min(1, Math.max(0, (e.clientX - b.left) / b.width)), y: Math.min(1, Math.max(0, (e.clientY - b.top) / b.height)) }; };
      sel.onpointerdown = e => { drag = { from: at01(e), moved: false, was: region }; sel.setPointerCapture(e.pointerId); };
      sel.onpointermove = e => {
        if (!drag) return; const p = at01(e), f = drag.from;
        if (!drag.moved && Math.hypot(p.x - f.x, p.y - f.y) < 0.01) return;
        drag.moved = true; tables = null;
        region = { x: Math.min(p.x, f.x), y: Math.min(p.y, f.y), w: Math.abs(p.x - f.x), h: Math.abs(p.y - f.y) }; paint();
      };
      sel.onpointerup = e => {
        if (!drag) return; const { moved } = drag, p = at01(e); drag = null;
        if (moved) { cols = null; extract(); return; }
        // 클릭: 고른 영역 안이면 열 경계를 넣거나 지운다
        if (!region || !tables || p.x <= region.x || p.x >= region.x + region.w || p.y < region.y || p.y > region.y + region.h) return;
        const now = tables[0].cols.slice(1, -1), near = now.findIndex(x => Math.abs(x - p.x) < 0.012);
        cols = near >= 0 ? now.filter((_, i) => i !== near) : [...now, p.x].sort((a, b) => a - b);
        extract();
      };
      $('#tall').onchange = extract;
      $('#tauto').onclick = () => { cols = null; extract(); };
    },
  });
}
