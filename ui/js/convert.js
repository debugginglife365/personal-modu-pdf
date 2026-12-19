// 합치기·나누기·그림↔PDF·인쇄 대화상자
import { $, $$, esc, stem, num, clamp, parseRanges, baseName, debounce, isImagePath, isPdfPath, bytesText, sleep } from './util.js';
import { S, D, hooks, vis, shownDocs, curIndex } from './state.js';
import { inv, errText, thumbUrl, imageUrl, pageUrl } from './api.js';
import { toast, openDlg, closeDlg, radios, val, sel1, errorDlg } from './kit.js';
import { ic } from './icons.js';
import { thumbHTML, lazyThumbs } from './thumbs.js';
import { track } from './gesture.js';
import { nearest } from './organize.js';
import { addDocState } from './docs.js';
import { extractPages } from './save.js';
import { runProgress } from './progress.js';

/* ---------- 순서를 바꿀 수 있는 목록 대화상자(합치기·그림→PDF) ---------- */
let sink = null;   // 열려 있는 목록 대화상자가 끌어놓은 파일을 받는 창구
const rowsAt = (x, y) => {
  const ml = $('#ml'); if (!ml) return null;
  const rows = $$('[data-mi]'), r = ml.getBoundingClientRect();
  const inside = x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
  return { rows, at: inside && rows.length ? nearest(rows, x, y, false).at : rows.length };
};
export const listDrop = {
  active: () => !!sink && !!$('#ml'),
  hover(x, y) {
    const w = this.active() && rowsAt(x, y); if (!w) return;
    $('#ml').classList.add('dropping');
    w.rows.forEach((r, i) => { r.style.boxShadow = i === w.at ? '0 -3px 0 var(--blue)' : (i === w.rows.length - 1 && w.at === w.rows.length ? '0 3px 0 var(--blue)' : ''); });
  },
  clear() { $('#ml')?.classList.remove('dropping'); $$('[data-mi]').forEach(r => { r.style.boxShadow = ''; }); },
  async add(paths, x, y) {
    if (!this.active()) return; this.clear();
    const ok = paths.filter(sink.accept); if (!ok.length) { toast(sink.hint); return; }
    await sink.add(ok, rowsAt(x, y).at);
  },
};

export function listDlg(opt) {
  const items = opt.items.slice();
  const update = () => {
    $('#ml').innerHTML = items.map((it, i) => `<div class="out" data-mi="${i}" tabindex="0" style="cursor:grab;touch-action:none"><span class="sub">${num(i + 1)}</span>${it.mini}<span class="nm"><b>${esc(it.name)}</b><br><span class="sub">${it.sub}</span></span><span class="mini"><button class="ghost" data-up="${i}" aria-label="위로">${ic('up')}</button><button class="ghost" data-dn="${i}" aria-label="아래로">${ic('down')}</button><button class="ghost" data-rm="${i}" aria-label="빼기">${ic('x')}</button></span></div>`).join('') || '<p class="note">파일을 여기로 끌어다 놓거나 "파일 추가"를 눌러 주세요.</p>';
    opt.update(items);
  };
  const swap = (a, b) => { if (b < 0 || b >= items.length) return; const [x] = items.splice(a, 1); items.splice(b, 0, x); update(); $(`[data-mi="${b}"]`)?.focus(); };
  openDlg({
    title: opt.title,
    body: `<div class="two"><div>${opt.options}</div><div><div class="sub" style="margin-bottom:4px">끌어서 순서 변경 · Delete 빼기 · 파일을 끌어다 놓으면 바로 추가</div><div class="preview" id="ml"></div><div class="row" style="margin-top:6px"><button id="madd">${ic('plus')}파일 추가</button></div></div></div>`,
    buttons: [{ t: '취소' }, { t: opt.ok, c: 'pri', f: () => opt.done(items) }],
    onclose: () => { sink = null; opt.onclose && opt.onclose(items); },
    init: () => {
      sink = {
        accept: opt.accept || (() => true), hint: opt.hint || '이 파일은 넣을 수 없습니다',
        add: async (paths, at) => { const added = await opt.add(paths); if (added?.length) { items.splice(Math.min(at, items.length), 0, ...added); update(); $(`[data-mi="${Math.min(at, items.length - 1)}"]`)?.scrollIntoView({ block: 'nearest' }); } },
      };
      $('#madd').onclick = async () => { const added = await opt.add(); if (added?.length) { items.push(...added); update(); } };
      $('#modal .c').oninput = () => opt.update(items);
      const ml = $('#ml');
      ml.onclick = e => { const b = e.target.closest('button'); if (!b) return; if (b.dataset.up != null) swap(+b.dataset.up, +b.dataset.up - 1); if (b.dataset.dn != null) swap(+b.dataset.dn, +b.dataset.dn + 1); if (b.dataset.rm != null) { opt.removed && opt.removed(items[+b.dataset.rm]); items.splice(+b.dataset.rm, 1); update(); } };
      ml.onkeydown = e => {
        const r = e.target.closest('[data-mi]'); if (!r) return; const i = +r.dataset.mi;
        if (e.key === 'Delete') { opt.removed && opt.removed(items[i]); items.splice(i, 1); update(); $(`[data-mi="${Math.min(i, items.length - 1)}"]`)?.focus(); }
        if (e.key === 'ArrowUp') { e.preventDefault(); swap(i, i - 1); }
        if (e.key === 'ArrowDown') { e.preventDefault(); swap(i, i + 1); }
      };
      ml.onpointerdown = e => {
        const r = e.target.closest('[data-mi]'); if (!r || e.target.closest('button')) return; const from = +r.dataset.mi; r.focus(); let to = from;
        track(ev => { const rows = $$('[data-mi]'), nx = nearest(rows, ev.clientX, ev.clientY, false); to = nx.at > from ? nx.at - 1 : nx.at; rows.forEach((x, i) => { x.style.outline = i === to ? '2px solid var(--blue)' : ''; }); }, () => { if (to !== from) swap(from, to); else update(); }, update);
      };
      update();
    },
  });
}
const docMini = (docId, pageId) => `<span class="tbox" style="width:34px;height:48px"><img alt="" src="${thumbUrl(docId, pageId, { w: 96, v: 'm' })}"></span>`;

/* ---------- 합치기 ---------- */
export function dlgMerge() {
  const temp = [];   // 이 창에서 파일로 추가해 연 임시 문서(합친 뒤 닫는다)
  const items = shownDocs().filter(d => vis(d).length).map(d => ({ docId: d.id, name: d.st.name, count: vis(d).length, sub: `${num(vis(d).length)}쪽`, mini: docMini(d.id, vis(d)[0].id) }));
  const closeTemps = keep => temp.filter(t => !keep.has(t)).forEach(t => inv('close_document', { docId: t }).catch(() => {}));
  listDlg({
    title: '파일 합치기', ok: '합친 문서 만들기', items,
    options: `${radios('mm', [['seq', '순서대로 이어 붙이기', '목록 순서 그대로'], ['zip', '앞면·뒷면 번갈아 합치기', '양면 스캔: 1번 파일=앞면, 2번 파일=뒷면']], 'seq')}<label class="opt"><input type="checkbox" id="rev" checked><span><b>뒷면은 거꾸로 읽기</b><br><span class="sub">번갈아 합칠 때만</span></span></label><div class="field"><label for="nm">새 이름</label><input type="text" id="nm" value="합친문서.pdf"></div><div class="note" id="sum"></div>`,
    accept: p => isPdfPath(p) || isImagePath(p), hint: '합치기에는 PDF와 그림 파일만 넣을 수 있습니다',
    add: async given => {
      let paths = given; if (!paths) try { paths = await inv('pick_open_files', { kind: 'any', multiple: true }); } catch (e) { toast(errText(e)); return []; }
      const out = [];
      for (const p of paths) {
        try {
          let st;
          if (isImagePath(p)) st = await inv('images_to_document', { paths: [p], pageSize: 'fit', marginPt: 0, name: baseName(p) });
          else { const r = await inv('open_documents', { paths: [p] }); if (r.failed.length) { toast(`${baseName(p)}: ${r.failed[0].code === 'PASSWORD_REQUIRED' ? '암호 파일은 먼저 열어서 합쳐 주세요' : r.failed[0].message}`); continue; } st = r.opened[0]; }
          const pg = st.pages.filter(x => !x.deleted); temp.push(st.id);
          out.push({ docId: st.id, name: baseName(p), count: pg.length, sub: `${num(pg.length)}쪽`, mini: docMini(st.id, pg[0].id) });
        } catch (e) { toast(`${baseName(p)}: ${errText(e)}`); }
      }
      return out;
    },
    removed: it => { if (temp.includes(it.docId)) { inv('close_document', { docId: it.docId }).catch(() => {}); temp.splice(temp.indexOf(it.docId), 1); } },
    update: its => {
      const t = its.reduce((a, x) => a + x.count, 0), bad = val('mm') === 'zip' && its.length !== 2;
      $('#sum').textContent = bad ? '번갈아 합치기는 파일 2개일 때만 됩니다' : `결과: 파일 ${num(its.length)}개 → ${num(t)}쪽 문서 1개`;
      $('#db1').disabled = !its.length || bad;
    },
    done: async its => {
      const zip = val('mm') === 'zip', name = $('#nm').value.trim() || '합친문서.pdf';
      try {
        const st = await inv('documents_merge', { docIds: its.map(x => x.docId), name, interleave: zip, reverseSecond: zip && $('#rev').checked });
        temp.length = 0; closeTemps(new Set(its.map(x => x.docId)));
        closeDlg(); its.forEach(x => { if (!shownDocs().some(d => d.id === x.docId)) inv('close_document', { docId: x.docId }).catch(() => {}); });
        addDocState(st, { forceDirty: true }); S.mode = 'organize'; hooks.render(); toast(`${num(st.pages.length)}쪽으로 합쳤습니다. 확인 후 저장하세요`);
      } catch (e) { errorDlg('합치지 못했습니다', errText(e)); }
    },
    onclose: () => { temp.forEach(t => inv('close_document', { docId: t }).catch(() => {})); },
  });
}

/* ---------- 그림 → PDF ---------- */
export function dlgImg2Pdf(initial) {
  const info = {};
  const mk = async p => { const r = await inv('image_register_file', { path: p }); info[p] = r; return { path: p, name: baseName(p), sub: `${num(r.wPx)}×${num(r.hPx)}`, mini: `<span class="tbox" style="width:34px;height:48px"><img alt="" src="${imageUrl(r.imageId)}" style="object-fit:contain"></span>` }; };
  const run = async () => {
    const items = []; if (initial) for (const p of initial) { try { items.push(await mk(p)); } catch { /* 건너뜀 */ } }
    listDlg({
      title: '그림을 PDF로', ok: 'PDF 만들기', items,
      options: `${sel1('ps', '용지', [['a4', 'A4'], ['letter', 'Letter'], ['fit', '그림 크기 그대로']])}${sel1('pm', '여백', [['0', '없음'], ['18', '좁게'], ['36', '보통']], '18')}<div class="field"><label for="nm">새 이름</label><input type="text" id="nm" value="그림모음.pdf"></div><div class="note" id="sum"></div>`,
      accept: isImagePath, hint: '그림 파일(JPG·PNG 등)만 넣을 수 있습니다',
      add: async given => { let ps = given; if (!ps) try { ps = await inv('pick_open_files', { kind: 'image', multiple: true }); } catch (e) { toast(errText(e)); return []; } const out = []; for (const p of ps) { try { out.push(await mk(p)); } catch (e) { toast(`${baseName(p)}: ${errText(e)}`); } } return out; },
      update: its => { $('#sum').textContent = `결과: ${$('#ps').selectedOptions[0].text} · ${num(its.length)}쪽`; $('#db1').disabled = !its.length; },
      done: async its => {
        try {
          const st = await inv('images_to_document', { paths: its.map(x => x.path), pageSize: $('#ps').value, marginPt: +$('#pm').value, name: $('#nm').value.trim() || '그림모음.pdf' });
          closeDlg(); addDocState(st, { forceDirty: true }); S.mode = 'viewer'; hooks.render();
        } catch (e) { errorDlg('PDF를 만들지 못했습니다', errText(e)); }
      },
    });
  };
  run();
}

/* ---------- 나누기 ---------- */
export function dlgSplit(preset) {
  const d = D(); if (!d) return; const v = vis(d); if (!v.length) return;
  const n = v.length, sel = v.filter(p => d.sel.has(p.id)).map(p => p.id);
  let spec = null, plan = null, seq = 0;
  const readSpec = () => {
    const m = val('sm');
    if (m === 'sel') return sel.length ? { kind: 'selection', pageIds: sel } : null;
    if (m === 'range') { const t = $('#rg').value.replace(/\s/g, ''); return parseRanges(t, n) ? { kind: 'ranges', ranges: t } : null; }
    if (m === 'every') return { kind: 'every_n', n: clamp(+$('#ev').value || 1, 1, n) };
    if (m === 'each') return { kind: 'single' };
    if (m === 'size') return { kind: 'max_size', maxBytes: Math.round(Math.max(.1, +$('#mb').value || 2) * 1048576) };
    if (m === 'chap') return { kind: 'chapters', level: +$('#cl').value || 1 };
    return null;
  };
  const refresh = debounce(async () => {
    spec = readSpec(); const me = ++seq, m = val('sm');
    if (!spec) { plan = null; $('#pv').innerHTML = `<p class="note warn">${m === 'sel' ? '먼저 페이지 정리에서 쪽을 선택해 주세요.' : `범위를 1-3, 4-7 처럼 입력해 주세요 (1~${num(n)}).`}</p>`; $('#db1').textContent = '만들기'; $('#db1').disabled = true; return; }
    $('#pv').innerHTML = '<p class="sub">미리보기를 계산하는 중…</p>';
    try {
      const r = await inv('split_plan', { docId: d.id, spec }); if (me !== seq) return; plan = r.parts;
      const byId = new Map(v.map((p, i) => [p.id, i]));
      $('#pv').innerHTML = plan.map(pt => { const idx = pt.pageIds.map(i => byId.get(i) + 1); return `<div class="out"><span class="nm"><b>${esc(pt.name)}</b><br><span class="sub">${num(pt.pageIds.length)}쪽 (${num(idx[0])}${idx.length > 1 ? '~' + num(idx.at(-1)) : ''}쪽)</span></span><span class="mini">${pt.pageIds.slice(0, 4).map(i => thumbHTML(d, v[byId.get(i)], 31, 44)).join('')}${pt.pageIds.length > 4 ? `<span class="sub">+${num(pt.pageIds.length - 4)}</span>` : ''}</span></div>`; }).join('');
      lazyThumbs($('#pv'), $('#pv'));
      $('#db1').textContent = m === 'sel' ? '선택한 쪽 저장' : `파일 ${num(plan.length)}개 만들기`; $('#db1').disabled = !plan.length;
    } catch (e) { if (me === seq) { $('#pv').innerHTML = `<p class="note warn">${esc(errText(e))}</p>`; $('#db1').disabled = true; } }
  }, 180);
  openDlg({
    title: '파일 나누기',
    body: `<div class="two"><div>${radios('sm', [['range', '범위로 나누기', '범위마다 파일 하나'], ['every', 'N쪽마다', ''], ['each', '낱장으로', `${num(n)}개 파일`], ['size', '파일 크기별', '메일 첨부 용량에 맞춤'], ['chap', '목차(북마크)별', '장·절마다 파일 하나'], ['sel', '선택한 쪽만 저장', sel.length ? `${num(sel.length)}쪽 선택됨` : '선택한 쪽 없음']], preset || 'range')}
    <div class="field"><label for="rg">범위</label><input type="text" id="rg" value="1-${Math.ceil(n / 2)}, ${Math.ceil(n / 2) + 1}-${n}"></div><div class="field"><label for="ev">N쪽마다</label><input type="number" id="ev" value="2" min="1" max="${n}" style="width:80px"></div><div class="field"><label for="mb">크기(MB)</label><input type="number" id="mb" value="2" min="0.1" step="0.5" style="width:80px"></div><div class="field"><label for="cl">목차 단계</label><select id="cl"><option value="1">1단계 (장)</option><option value="2">2단계까지 (절)</option><option value="3">3단계까지</option></select></div></div>
    <div><div class="sub" style="margin-bottom:4px">결과 미리보기 · 저장할 폴더는 다음 화면에서 고릅니다</div><div class="preview" id="pv"></div></div></div>`,
    buttons: [{ t: '취소' }, { t: '만들기', c: 'pri', f: async () => {
      if (!spec) return;
      if (spec.kind === 'selection') { closeDlg(); await extractPages(d, spec.pageIds); return; }
      let dir; try { dir = await inv('pick_folder'); } catch (e) { toast(errText(e)); return; }
      if (!dir) return;
      closeDlg(); splitRun(d, spec, dir);
    } }],
    init: () => {
      $('#modal .c').oninput = e => { if (e.target.id === 'rg') $('[name=sm][value=range]').checked = true; if (e.target.id === 'ev') $('[name=sm][value=every]').checked = true; if (e.target.id === 'cl') $('[name=sm][value=chap]').checked = true; if (e.target.id === 'mb') $('[name=sm][value=size]').checked = true; refresh(); };
      $('#modal .c').onchange = refresh; refresh();
    },
  });
}
async function splitRun(d, spec, dir) {
  const end = runProgress('나누는 중', '파일을 만드는 중…', ['split']);
  try {
    const r = await inv('split_save', { docId: d.id, spec, dir, options: { mode: 'auto', stripHidden: true, dpi: S.settings.defaultDpi || 200 } });
    end(); const tot = r.files.reduce((a, f) => a + f.bytes, 0);
    openDlg({ title: '나누기 완료', sm: 1, body: `<p><b>파일 ${num(r.files.length)}개</b>를 만들었습니다 (${bytesText(tot)}).</p><ul>${r.files.slice(0, 12).map(f => `<li>${esc(baseName(f.path))} · ${num(f.pages)}쪽 · ${bytesText(f.bytes)}</li>`).join('')}${r.files.length > 12 ? `<li class="sub">외 ${num(r.files.length - 12)}개</li>` : ''}</ul><p class="sub">원본 파일은 그대로입니다.</p>`, buttons: [{ t: '확인', c: 'pri' }] });
  } catch (e) { end(); errorDlg('나누지 못했습니다', errText(e)); }
}

/* ---------- PDF → 그림 ---------- */
export function dlgPdf2Img() {
  const d = D(); if (!d) return; const v = vis(d); if (!v.length) return;
  const pick = () => { const r = $('#rr').value; return r === 'cur' ? [v[curIndex(d)]] : r === 'sel' ? v.filter(p => d.sel.has(p.id)) : v; };
  const update = () => {
    const f = val('fmt'), pg = pick(), dpi = +$('#dpi').value;
    $('#pv').innerHTML = pg.map(p => `<div class="out">${thumbHTML(d, p, 31, 44)}<span class="nm"><b>${esc(stem(d.st.name))}_${String(v.indexOf(p) + 1).padStart(3, '0')}.${f}</b><br><span class="sub">${num(Math.round(p.wPt * dpi / 72))}×${num(Math.round(p.hPt * dpi / 72))}</span></span></div>`).join('') || '<p class="note warn">선택한 쪽이 없습니다.</p>';
    lazyThumbs($('#pv'), $('#pv')); $('#db1').disabled = !pg.length; $('#db1').textContent = `그림 ${num(pg.length)}개 저장`;
  };
  openDlg({
    title: 'PDF를 그림으로',
    body: `<div class="two"><div>${radios('fmt', [['png', 'PNG', '글자가 선명함'], ['jpg', 'JPG', '용량이 작음']], 'png')}${sel1('dpi', '해상도', [['96', '96 dpi (화면용)'], ['150', '150 dpi (보통)'], ['300', '300 dpi (인쇄용)']], '150')}${sel1('rr', '범위', [['all', `전체 ${num(v.length)}쪽`], ['cur', '현재 쪽'], ['sel', '선택한 쪽']])}</div><div><div class="sub" style="margin-bottom:4px">결과 미리보기 · 저장할 폴더는 다음 화면에서 고릅니다</div><div class="preview" id="pv"></div></div></div>`,
    buttons: [{ t: '취소' }, { t: '저장', c: 'pri', f: async () => {
      const pg = pick(), fmt = val('fmt') || 'png', dpi = +$('#dpi').value || 150; let dir; try { dir = await inv('pick_folder'); } catch (e) { toast(errText(e)); return; } if (!dir) return;
      closeDlg(); const end = runProgress('그림으로 저장하는 중', '쪽을 그림으로 바꾸는 중…', ['images']);
      try { const r = await inv('doc_to_images', { docId: d.id, pageIds: pg.map(p => p.id), dir, format: fmt, dpi }); end(); toast(`그림 ${num(r.files.length)}개를 저장했습니다`); } catch (e) { end(); errorDlg('저장하지 못했습니다', errText(e)); }
    } }],
    init: () => { $('#modal .c').oninput = update; $('#modal .c').onchange = update; update(); },
  });
}

/* ---------- 인쇄: 인쇄 전용 레이아웃에 쪽 그림을 깔고 WebView 인쇄 대화상자를 연다 ---------- */
export function dlgPrint() {
  const d = D(); if (!d) return; const v = vis(d); if (!v.length) return;
  openDlg({
    title: '인쇄', sm: 1,
    body: `${sel1('pr', '범위', [['all', `전체 ${num(v.length)}쪽`], ['cur', `현재 쪽 (${curIndex(d) + 1})`], ['sel', `선택한 쪽 (${num(v.filter(p => d.sel.has(p.id)).length)})`]])}<p class="sub">프린터·매수·양면은 다음에 나오는 Windows 인쇄 창에서 고릅니다. 가림·서명이 들어간 모습으로 인쇄합니다.</p>`,
    buttons: [{ t: '취소' }, { t: '인쇄', c: 'pri', f: async () => {
      const r = $('#pr').value, pg = r === 'cur' ? [v[curIndex(d)]] : r === 'sel' ? v.filter(p => d.sel.has(p.id)) : v;
      if (!pg.length) { toast('인쇄할 쪽이 없습니다'); return; }
      closeDlg(); await printPages(d, pg);
    } }],
  });
}
export async function printPages(d, pg) {
  const area = $('#printarea'); area.innerHTML = '';
  const imgs = pg.map(p => { const i = new Image(); i.alt = ''; i.src = pageUrl(d.id, p.id, { s: 2, ov: 1, fmt: 'jpg', q: 90 }); area.append(i); return i; });
  toast('인쇄할 쪽을 준비하는 중…');
  await Promise.all(imgs.map(i => i.decode().catch(() => {})));
  const clean = () => { area.innerHTML = ''; removeEventListener('afterprint', clean); };
  addEventListener('afterprint', clean);
  try { await inv('print_pages', { docId: d.id, pageIds: pg.map(p => p.id) }); } catch (e) { clean(); errorDlg('인쇄를 시작하지 못했습니다', errText(e)); return; }
  await sleep(500);
}
