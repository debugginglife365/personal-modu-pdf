// 모든 도구 화면과 도구 대화상자(옵션 선택 -> 결과 미리보기 -> 확인)
import { $, $$, esc, num, stem, bytesText, baseName } from './util.js';
import { S, D, hooks, vis, curIndex, curPage } from './state.js';
import { inv, errText, imageUrl } from './api.js';
import { toast, undoToast, openDlg, closeDlg, radios, val, sel1, errorDlg } from './kit.js';
import { thumbHTML, lazyThumbs } from './thumbs.js';
import { mutate, pickAndOpen, targets } from './docs.js';
import { placeVisible, armPlace, mk } from './edit.js';
import { quickSave } from './save.js';
import { dlgMerge, dlgImg2Pdf, dlgSplit, dlgPdf2Img } from './convert.js';
import { autoFind } from './mask.js';
import { runProgress } from './progress.js';
import { officeToPdf, pdfToOffice, dlgTable } from './office.js';
import { dlgOcr } from './ocr.js';
import { addDocState } from './docs.js';
import { B } from './icons.js';
import { dlgInfo, dlgPerms, dlgAnnots, dlgResize, dlgRegions, dlgImages, dlgStamp, dlgCompare, dlgBatch } from './extra.js';

const TOOLS = {
  '보기·정리': [['뷰어', '연속 스크롤·확대·검색', 'viewer'], ['합치기', '여러 파일을 한 문서로', 'merge'], ['나누기', '범위·N쪽·낱장', 'split'], ['파일 크기·쪽수별 나누기', '메일 첨부 용량에 맞춤', 'splitsize'], ['회전', '선택한 쪽 돌리기', 'organize'], ['삭제', 'Delete 키로 바로', 'organize'], ['순서 변경', '끌어서 옮기기', 'organize'], ['페이지 추출', '선택한 쪽만 새 파일', 'extract'], ['빈 페이지 지우기', '스캔본 빈 쪽 정리', 'blank'], ['여백 자르기', '가장자리 잘라내기', 'crop'], ['모아찍기', '한 장에 2쪽·4쪽', 'nup']],
  '마스킹·보안': [['마스킹', '끌어서 가리고 이미지화 저장', 'mask'], ['개인정보 자동 찾기', '주민·전화·계좌·사업자·여권 등', 'auto'], ['단어 입력해 모두 가리기', '이름·회사명 한 번에', 'word'], ['숨은 요소 제거', '작성자·주석·첨부파일', 'hidden'], ['암호 설정·해제', '열기 암호', 'password']],
  '서명·삽입': [['서명·도장', '보관함은 이 PC에만', 'sign'], ['주석·글자 넣기', '글자·메모·형광펜', 'note'], ['이미지 넣기', '로고·사진 얹기', 'image'], ['워터마크', '대외비 등', 'watermark'], ['페이지 번호', '아래 가운데 등', 'pagenum'], ['양식 평면화', '입력 칸을 고정', 'flatten']],
  '변환·최적화': [['그림 → PDF', 'JPG·PNG 묶기', 'img2pdf'], ['PDF → 그림', '해상도 선택', 'pdf2img'], ['PDF → 텍스트', '글자만 txt로', 'text'], ['PDF → Word', 'MS Word로 docx 만들기', 'docx'], ['PDF → PowerPoint', '쪽마다 그림 한 장 pptx', 'pptx'], ['표 → Excel', '표 영역을 끌어 xlsx로', 'table'], ['Word·PowerPoint → PDF', '설치된 MS Office로 변환', 'office'], ['글자 인식(OCR)', '스캔본을 검색 가능하게', 'ocr'], ['용량 줄이기', '압축', 'compress'], ['스캔본 대비·밝기 조정', '흐린 스캔 또렷하게', 'adjust'], ['기울어진 스캔 바로잡기', '삐뚤어진 쪽을 똑바로', 'deskew']],
  '쪽 다루기': [['용지 크기·배율 바꾸기', 'A4·Letter에 맞추거나 비율로 줄이고 늘리기', 'resize'], ['한 쪽을 구역별로 나누기', '책 펼침면·한 장에 두 쪽 스캔 나누기', 'regions'], ['목차별 나누기', '북마크(장·절)마다 파일 하나', 'chapters'], ['다른 PDF 겹쳐 넣기', '양식지·배경 PDF를 각 쪽 위나 아래에', 'stamp'], ['포함된 이미지 꺼내기', '문서 안의 그림을 파일로', 'images']],
  '문서 관리': [['문서 정보 보기·편집', '제목·작성자·키워드, 제목으로 파일 이름', 'info'], ['인쇄·복사 제한', '권한 암호로 잠그기', 'perms'], ['주석 모두 지우기', '메모·형광펜·링크', 'annots']],
  '비교·일괄': [['두 문서 비교', '바뀐 쪽과 글자 찾기', 'compare'], ['여러 파일 일괄 처리', '워터마크·압축 등을 한 번에', 'batch']],
};
if (navigator.platform.startsWith('Mac')) { const g = TOOLS['변환·최적화']; for (let i = g.length - 1; i >= 0; i--) if (['docx', 'pptx', 'office'].includes(g[i][2])) g.splice(i, 1); }
export const toolsHTML = () => `<div class="tools"><div class="top"><input type="text" id="tq" placeholder="도구 검색 (예: 합치기, 암호, 워터마크)" aria-label="도구 검색" value="${esc(S.tf.q)}"></div><div class="chips">${['전체', ...Object.keys(TOOLS)].map(c => `<button class="${S.tf.cat === c ? 'on' : ''}" data-act="toolCat" data-arg="${c}">${c}</button>`).join('')}</div><div id="tl"></div></div>`;
export function paintTools() {
  const q = S.tf.q.trim().toLowerCase().replace(/\s/g, ''); let h = '';
  for (const [c, list] of Object.entries(TOOLS)) {
    if (S.tf.cat !== '전체' && S.tf.cat !== c) continue;
    const f = list.filter(t => (t[0] + t[1] + c).toLowerCase().replace(/\s/g, '').includes(q));
    if (f.length) h += `<div class="tcat"><h4>${c}</h4><div class="tgrid">${f.map(t => `<button class="tc" data-act="runTool" data-arg="${t[0]}"><b>${t[0]}</b><span class="sub">${t[1]}</span></button>`).join('')}</div></div>`;
  }
  $('#tl').innerHTML = h || '<p class="sub">맞는 도구가 없습니다.</p>';
}
export function bindTools() { $('#tq').oninput = e => { S.tf.q = e.target.value; paintTools(); }; paintTools(); }

export async function runTool(name) {
  const a = Object.values(TOOLS).flat().find(t => t[0] === name)?.[2]; if (!a) return;
  if (a === 'merge') { leaveTools(); dlgMerge(); return; }
  if (a === 'img2pdf') { leaveTools(); dlgImg2Pdf(); return; }
  if (a === 'batch') { leaveTools(); dlgBatch(); return; }
  if (a === 'office') { leaveTools(); hooks.render(); officeToPdf(); return; }
  if (a === 'ocr' && !D()) { toast('먼저 문서를 열어 주세요'); return; }
  if (!D()) { toast('먼저 PDF를 열어 주세요'); leaveTools(); if (!await pickAndOpen()) { hooks.render(); return; } }
  leaveTools();
  if (['viewer', 'organize', 'mask', 'sign', 'insert'].includes(a)) { hooks.setMode(a); return; }
  if (a === 'extract') { hooks.setMode('organize'); toast('쪽을 고른 뒤 "선택한 쪽만 새 파일로"를 누르세요'); return; }
  if (a === 'auto' || a === 'word') { hooks.setMode('mask'); if (a === 'auto') autoFind(); else $('#word')?.focus(); return; }
  hooks.setMode('viewer');
  if (a === 'split') return dlgSplit();
  if (a === 'splitsize') return dlgSplit('size');
  if (a === 'pdf2img') return dlgPdf2Img();
  if (a === 'ocr') return dlgOcr();
  if (a === 'chapters') return dlgSplit('chap');
  if (a === 'docx') return pdfToOffice('docx');
  if (a === 'pptx') return pdfToOffice('pptx');
  if (a === 'table') return dlgTable();
  const X = { info: dlgInfo, perms: dlgPerms, annots: dlgAnnots, resize: dlgResize, regions: dlgRegions, images: dlgImages, stamp: dlgStamp, compare: dlgCompare }[a];
  if (X) return X();
  return dlgTool(a);
}
function leaveTools() { if (S.mode === 'tools') { S.mode = S.prevMode || 'viewer'; } }

/* ---------- 미리보기 그리기 ---------- */
function prevPage(d, p, extra = {}) {
  let h = thumbHTML(d, p, 320, 300);
  if (extra.filter) h = h.replace('<img ', `<img style="filter:${extra.filter}" `);
  if (extra.inner) h = h.replace(/<\/div>$/, extra.inner + '</div>');
  return `<div style="display:flex;justify-content:center">${h}</div>`;
}
async function scanPages(d) { try { const r = await inv('scan_text_layers', { docId: d.id }); return new Set(r.filter(x => !x.hasText).map(x => x.pageId)); } catch { return new Set(); } }

async function dlgTool(kind) {
  const d = D(); if (!d) return; const v = vis(d); if (!v.length) { toast('먼저 문서를 열어 주세요'); return; }
  const cur = curPage(d);
  const scope = sel1('scope', '적용할 쪽', [['all', `전체 ${num(v.length)}쪽`], ['cur', `현재 쪽 (${curIndex(d) + 1})`]]);
  const list = () => ($('#scope')?.value === 'cur' ? [cur] : v);
  const preview = h => `<div class="two"><div id="to">__OPT__</div><div><div class="sub" style="margin-bottom:4px">미리보기</div><div class="preview" id="tv"></div></div></div>`.replace('__OPT__', h);
  const apply = async (cmd, args, msg) => { closeDlg(); if (await mutate(d, cmd, args)) undoToast(msg); };
  let scans = new Set(), imgInfo = null, blanks = [];
  if (kind === 'adjust' || kind === 'deskew') scans = await scanPages(d);
  if (kind === 'blank') { try { blanks = await inv('blank_detect', { docId: d.id }); } catch (e) { toast(errText(e)); return; } }
  let hidden = null; if (kind === 'hidden') { try { hidden = await inv('inspect_hidden', { docId: d.id }); } catch (e) { toast(errText(e)); return; } }
  const T = {
    watermark: {
      title: '워터마크', ok: '넣기',
      opt: `<div class="field"><label for="wt">글자</label><input type="text" id="wt" value="${esc(d.pend.wm?.text || '대외비')}"></div><div class="field"><label for="wo">진하기</label><input type="range" id="wo" min="10" max="60" value="${Math.round((d.pend.wm?.opacity ?? .25) * 100)}"></div><div class="field"><label for="wa">기울기</label><input type="range" id="wa" min="0" max="60" value="${d.pend.wm?.angleDeg ?? 30}"></div><p class="note">모든 쪽에 넣고, 저장할 때 파일에 새겨집니다. 지금 화면에서도 미리 보입니다.</p>`,
      view: () => prevPage(d, cur, { inner: `<div class="pwm" style="font-size:34px;transform:rotate(-${$('#wa').value}deg);opacity:${$('#wo').value / 100}">${esc($('#wt').value)}</div>` }),
      run: () => { const t = $('#wt').value.trim(); if (!t) { toast('글자를 입력해 주세요'); return; } d.pend.wm = { text: t, fontSizePt: 60, color: '#808080', opacity: +$('#wo').value / 100, angleDeg: +$('#wa').value }; closeDlg(); hooks.render(); toast('저장할 때 워터마크를 넣습니다'); },
      left: d.pend.wm ? '<button id="wclr" class="danger">워터마크 빼기</button>' : '',
      init: () => { const b = $('#wclr'); if (b) b.onclick = () => { d.pend.wm = null; closeDlg(); hooks.render(); toast('워터마크를 뺐습니다'); }; },
    },
    pagenum: {
      title: '페이지 번호', ok: '넣기',
      opt: `${sel1('nf', '모양', [['{n}', '1'], ['{n} / {total}', '1 / 9'], ['- {n} -', '- 1 -']], d.pend.pnum?.format || '{n} / {total}')}${sel1('np', '위치', [['bottom_center', '아래 가운데'], ['bottom_right', '아래 오른쪽'], ['bottom_left', '아래 왼쪽'], ['top_center', '위 가운데'], ['top_right', '위 오른쪽'], ['top_left', '위 왼쪽']], d.pend.pnum?.position || 'bottom_center')}<div class="field"><label for="ns">시작 번호</label><input type="number" id="ns" min="0" value="${d.pend.pnum?.startAt ?? 1}" style="width:80px"></div><p class="note">모든 쪽에 넣고, 저장할 때 파일에 새겨집니다.</p>`,
      view: () => { const i = curIndex(d), t = $('#nf').value.replace('{n}', i + (+$('#ns').value || 0)).replace('{total}', v.length), pos = $('#np').value; return prevPage(d, cur, { inner: `<div class="pnum" style="${pos.startsWith('top') ? 'top' : 'bottom'}:6px;text-align:${pos.endsWith('left') ? 'left' : pos.endsWith('right') ? 'right' : 'center'};padding:0 8px;font-size:11px">${esc(t)}</div>` }); },
      run: () => { d.pend.pnum = { position: $('#np').value, format: $('#nf').value, startAt: +$('#ns').value || 0, fontSizePt: 10, color: '#000000' }; closeDlg(); hooks.render(); toast('저장할 때 쪽 번호를 넣습니다'); },
      left: d.pend.pnum ? '<button id="nclr" class="danger">쪽 번호 빼기</button>' : '',
      init: () => { const b = $('#nclr'); if (b) b.onclick = () => { d.pend.pnum = null; closeDlg(); hooks.render(); toast('쪽 번호를 뺐습니다'); }; },
    },
    crop: {
      title: '여백 자르기', ok: '자르기',
      opt: `<div class="field"><label for="cr">자를 폭</label><input type="range" id="cr" min="1" max="12" value="5"><span id="crv" class="sub">5%</span></div>${scope}<p class="note warn">자른 바깥 내용은 파일 안에 남아 있을 수 있습니다. 개인정보는 "마스킹"으로 지우세요.</p>`,
      view: () => { const c = +$('#cr').value; $('#crv').textContent = c + '%'; return prevPage(d, cur, { inner: `<div style="position:absolute;inset:${c}%;box-shadow:0 0 0 999px var(--fill);outline:1px dashed var(--faint)"></div>` }); },
      run: () => { const c = +$('#cr').value / 100, ids = list().map(p => p.id); return apply('pages_crop', { pageIds: ids, crop: { l: c, t: c, r: c, b: c } }, '여백을 잘랐습니다'); },
    },
    adjust: {
      title: '스캔본 대비·밝기 조정', ok: '적용',
      opt: `<div class="field"><label for="br">밝기</label><input type="range" id="br" min="60" max="150" value="110"></div><div class="field"><label for="ct">대비</label><input type="range" id="ct" min="60" max="200" value="130"></div><label class="opt"><input type="checkbox" id="gr"><span><b>흑백으로</b></span></label><label class="opt"><input type="checkbox" id="th"><span><b>글자만 또렷하게 (2값화)</b><br><span class="sub">흐린 스캔 문서용. 사진은 망가질 수 있습니다</span></span></label>${sel1('scope', '적용할 쪽', [['scan', `스캔 그림 쪽 ${num(v.filter(p => scans.has(p.id)).length)}개`], ['cur', `현재 쪽 (${curIndex(d) + 1})`], ['all', '전체']])}`,
      view: () => prevPage(d, cur, { filter: `brightness(${$('#br').value}%) contrast(${$('#ct').value}%)${$('#gr').checked || $('#th').checked ? ' grayscale(1)' : ''}` }),
      run: () => { const m = $('#scope').value, l = m === 'all' ? v : m === 'cur' ? [cur] : v.filter(p => scans.has(p.id)); if (!l.length) { toast('스캔 그림 쪽이 없습니다'); return; } const adj = { brightness: Math.max(-1, Math.min(1, (+$('#br').value - 100) / 100)), contrast: Math.max(-1, Math.min(1, (+$('#ct').value - 100) / 100)), grayscale: $('#gr').checked, threshold: $('#th').checked }; return apply('pages_adjust', { pageIds: l.map(p => p.id), adjust: adj }, `${num(l.length)}쪽의 밝기·대비를 바꿨습니다`); },
    },
    deskew: {
      title: '기울어진 스캔 바로잡기', ok: '바로잡기',
      opt: `${sel1('dm', '방법', [['auto', '자동 (쪽마다 기울기를 잼)'], ['manual', '직접 각도 정하기']])}<div class="field"><label for="da">각도</label><input type="range" id="da" min="-10" max="10" step="0.1" value="0"><span class="sub" id="dv"></span></div>${sel1('scope', '적용할 쪽', [['scan', `스캔 그림 쪽 ${num(v.filter(p => scans.has(p.id)).length)}개`], ['cur', `현재 쪽 (${curIndex(d) + 1})`], ['all', '전체']])}<p class="note">바로잡은 쪽은 그림이 됩니다(글자 층은 사라짐). 가림상자·서명을 넣기 전, 글자 인식(OCR) 전에 먼저 하세요. 실행 취소할 수 있습니다.</p>`,
      view: () => { const man = $('#dm').value === 'manual', a = +$('#da').value; $('#da').disabled = !man; $('#dv').textContent = man ? `${a > 0 ? '+' : ''}${a.toFixed(1)}°` : '자동'; return prevPage(d, cur).replace('<img ', `<img style="transform:rotate(${man ? a : 0}deg)" `); },
      run: async () => {
        const m = $('#scope').value, l = m === 'all' ? v : m === 'cur' ? [cur] : v.filter(p => scans.has(p.id)); if (!l.length) { toast('스캔 그림 쪽이 없습니다'); return; }
        // 슬라이더는 그림을 돌릴 각도(시계 방향 +), 엔진은 기운 정도를 받으므로 부호를 뒤집는다
        const angle = $('#dm').value === 'manual' ? -$('#da').value : null; closeDlg();
        const end = runProgress('바로잡는 중', '기울기를 재고 쪽을 바로 세우는 중…', []);
        const r = await mutate(d, 'pages_deskew', { pageIds: l.map(p => p.id), angle }); end(); if (!r) return;
        const rest = `${r.straight ? ` · 이미 바른 쪽 ${num(r.straight)}` : ''}${r.skipped ? ` · 가림·서명이 있어 건너뜀 ${num(r.skipped)}` : ''}`;
        if (r.fixed) undoToast(`${num(r.fixed)}쪽을 바로잡았습니다${rest}`); else toast(`바로잡을 쪽이 없습니다${rest}`, null, null, 5000);
      },
    },
    note: {
      title: '주석·글자 넣기', ok: '넣기',
      opt: `${sel1('nk', '종류', [['text', '글자'], ['memo', '메모'], ['hl', '형광펜']])}<div class="field"><label for="nt">내용</label><input type="text" id="nt" value="확인 완료"></div><p class="sub">만든 뒤 쪽에서 놓을 곳을 클릭합니다. 넣은 뒤에도 끌어서 옮기고, Delete로 지웁니다.</p>`,
      view: () => prevPage(d, cur),
      run: async () => { const k = $('#nk').value, t = k === 'hl' ? '' : $('#nt').value.trim(); if (k !== 'hl' && !t) { toast('내용을 입력해 주세요'); return; } closeDlg(); hooks.setMode('insert'); armPlace(k === 'hl' ? mk.highlight() : mk.text(t, k === 'memo' ? 'memo' : 'text'), k === 'hl' ? '형광펜' : k === 'memo' ? '메모' : '글자'); },
    },
    image: {
      title: '이미지 넣기', ok: '넣기',
      opt: `<div class="field"><label>그림 파일</label><button id="ib">그림 고르기…</button></div><p class="sub" id="in">현재 화면의 쪽에 넣은 뒤 끌어서 옮기고 모서리로 크기를 바꿉니다.</p>`,
      view: () => (imgInfo ? `<div style="display:flex;justify-content:center"><img alt="" src="${imageUrl(imgInfo.imageId)}" style="max-width:100%;max-height:290px;background:var(--paper)"></div>` : prevPage(d, cur)),
      run: async () => { if (!imgInfo) { toast('그림을 골라 주세요'); return; } closeDlg(); hooks.setMode('insert'); await placeVisible(mk.image(imgInfo.imageId, imgInfo.wPx, imgInfo.hPx, 'image', .3)); },
      init: upd => { $('#ib').onclick = async () => { try { const ps = await inv('pick_open_files', { kind: 'image', multiple: false }); if (!ps.length) return; imgInfo = await inv('image_register_file', { path: ps[0] }); $('#in').textContent = baseName(ps[0]); upd(); } catch (e) { toast(errText(e)); } }; },
    },
    nup: {
      title: '모아찍기', ok: '새 파일 만들기',
      opt: `${sel1('nn', '한 장에', [['2', '2쪽'], ['4', '4쪽']])}${sel1('npz', '용지', [['a4', 'A4'], ['letter', 'Letter'], ['same', '원본 크기']])}<div class="note" id="sum"></div>`,
      view: () => { const k = +$('#nn').value, sheets = Math.ceil(v.length / k); $('#sum').textContent = `결과: ${num(v.length)}쪽 → ${num(sheets)}장 (새 파일)`; return `<div class="row">${Array.from({ length: Math.min(sheets, 6) }, (_, i) => `<div style="flex:none;display:grid;grid-template-columns:1fr 1fr;gap:3px;padding:5px;background:var(--paper)">${v.slice(i * k, i * k + k).map(p => thumbHTML(d, p, k === 2 ? 68 : 45, k === 2 ? 98 : 64)).join('')}</div>`).join('')}${sheets > 6 ? `<span class="sub">외 ${num(sheets - 6)}장</span>` : ''}</div>`; },
      run: async () => { const k = +$('#nn').value, ps = $('#npz').value, nm = `${stem(d.st.name)}_모아찍기.pdf`; closeDlg(); try { const st = await inv('nup_document', { docId: d.id, cols: k === 2 ? 2 : 2, rows: k === 2 ? 1 : 2, pageSize: ps, landscape: k === 2, name: nm }); addDocState(st, { forceDirty: true }); hooks.render(); toast('모아찍기 문서를 새 탭에 만들었습니다. 확인 후 저장하세요'); } catch (e) { errorDlg('모아찍기를 하지 못했습니다', errText(e)); } },
    },
    text: {
      title: 'PDF → 텍스트', ok: 'txt로 저장',
      opt: `${scope}<p class="sub">스캔 그림 쪽은 글자가 없어 빠집니다. 먼저 OCR을 실행하세요.</p>`,
      view: () => { const l = list(); return `<div class="note">${num(l.length)}쪽의 글자를 txt 파일(UTF-8)로 저장합니다. 저장 위치는 다음 화면에서 고릅니다.</div>`; },
      run: async () => { const ids = list().map(p => p.id); let path; try { path = await inv('pick_save_path', { suggestedName: stem(d.st.name) + '.txt', ext: 'txt' }); } catch (e) { toast(errText(e)); return; } if (!path) return; closeDlg(); try { const r = await inv('doc_to_text', { docId: d.id, pageIds: ids, path }); toast(`글자 ${num(r.chars)}자를 저장했습니다${r.pagesWithoutText ? ` (글자가 없는 ${num(r.pagesWithoutText)}쪽 제외)` : ''}`); } catch (e) { errorDlg('저장하지 못했습니다', errText(e)); } },
    },
    compress: {
      title: '용량 줄이기', ok: '새 파일로 저장',
      opt: radios('cl', [['low', '글자 유지 (권장)', '글자 선택·검색을 그대로 두고 내부만 다시 압축'], ['mid', '그림으로 변환 · 150 dpi', '스캔본용. 더 커지면 글자 유지로 저장'], ['high', '그림으로 변환 · 110 dpi', '스캔본용. 글자가 흐려질 수 있음. 더 커지면 글자 유지로 저장']], 'low'),
      view: () => `<div class="note ${val('cl') === 'low' ? '' : 'warn'}">${val('cl') === 'low' ? '글자 선택·검색은 그대로 유지됩니다. 줄어드는 정도는 파일에 따라 다릅니다.' : '그림으로 저장되면 글자 선택·검색이 되지 않습니다. 원본은 그대로 둡니다.'}</div>${prevPage(d, cur)}`,
      run: async () => { const m = val('cl'); closeDlg(); await quickSave(d, { compress: m === 'low' ? 'lossless' : m === 'mid' ? { imageDpi: 150, jpegQuality: 75 } : { imageDpi: 110, jpegQuality: 60 } }, '_압축', '압축'); },
    },
    hidden: {
      title: '숨은 요소 제거', ok: '제거해서 저장',
      opt: `<p class="note">문서에 들어 있는 숨은 정보를 모두 지운 새 파일을 만듭니다. 원본은 그대로 둡니다.</p>`,
      view: () => { const h = hidden; const rows = [['문서 정보(작성자 등)', h.metadata.length + (h.hasXmpMetadata ? 1 : 0)], ['주석', h.annotations], ['첨부파일', h.attachments], ['북마크', h.bookmarks], ['포함 스크립트', h.hasJavascript || h.hasOpenAction ? 1 : 0]]; return `<p class="sub">지울 항목 (이 문서를 검사한 결과)</p>${rows.map(r => `<div class="out"><span class="nm">${r[0]}</span><span class="sp"></span><span class="sub">${num(r[1])}개</span></div>`).join('')}${h.metadata.length ? `<p class="sub">문서 정보 항목: ${esc(h.metadata.join(', '))}</p>` : ''}`; },
      run: async () => { closeDlg(); await quickSave(d, { stripHidden: true }, '_정리', '숨은 요소 제거'); },
    },
    password: {
      title: '암호 설정·해제', ok: '새 파일로 저장',
      opt: `${radios('pw', [['set', '암호 설정', 'AES-256'], ['remove', '암호 해제', d.st.encrypted ? '지금 열려 있는 문서의 암호를 푼 새 파일' : '이 문서는 암호가 없습니다']], d.st.encrypted ? 'remove' : 'set')}<div class="field" id="p1f"><label for="p1">새 암호</label><input type="password" id="p1" autocomplete="off"></div><div class="field" id="p2f"><label for="p2">다시 입력</label><input type="password" id="p2" autocomplete="off"></div>`,
      view: () => { const set = val('pw') === 'set'; $('#p1f').style.display = $('#p2f').style.display = set ? '' : 'none'; return `<p class="note">${set ? '암호를 잊으면 파일을 열 수 없습니다. 앱은 암호를 저장하지 않습니다.' : '암호를 푼 새 파일을 만듭니다. 원본은 그대로 둡니다.'}</p>`; },
      run: async () => { const set = val('pw') === 'set'; if (set) { const a = $('#p1').value; if (!a) { toast('암호를 입력해 주세요'); return; } if (a !== $('#p2').value) { toast('두 암호가 다릅니다'); return; } closeDlg(); await quickSave(d, { password: { user: a, owner: a } }, '_암호', '암호 설정'); } else { if (!d.st.encrypted) { toast('이 문서는 암호가 걸려 있지 않습니다'); return; } closeDlg(); await quickSave(d, {}, '_암호해제', '암호 해제'); } },
    },
    flatten: {
      title: '양식 평면화', ok: '새 파일로 저장',
      opt: `<p class="note">입력 칸에 적은 값을 일반 내용으로 고정합니다. 받은 사람이 고치기 어려워집니다.</p>`,
      view: () => prevPage(d, cur),
      run: async () => { closeDlg(); await quickSave(d, { flattenForms: true }, '_평면화', '양식 평면화'); },
    },
    blank: {
      title: '빈 페이지 지우기', ok: `${num(blanks.length)}쪽 지우기`, off: !blanks.length,
      opt: blanks.length ? `<p class="note">빈 쪽 ${num(blanks.length)}개: ${blanks.map(id => v.findIndex(p => p.id === id) + 1).join(', ')}쪽</p>` : `<p class="note">빈 쪽이 없습니다.</p>`,
      view: () => (blanks.length ? `<div class="row">${blanks.map(id => `<div style="flex:none">${thumbHTML(d, v.find(p => p.id === id), 90, 126)}</div>`).join('')}</div>` : ''),
      run: async () => { closeDlg(); if (await mutate(d, 'pages_set_deleted', { pageIds: blanks, deleted: true })) undoToast(`빈 쪽 ${num(blanks.length)}개를 지웠습니다`); },
    },
  }[kind];
  if (!T) return;
  const upd = () => { $('#tv').innerHTML = T.view(); lazyThumbs($('#tv'), $('#tv')); };
  openDlg({
    title: T.title, body: preview(T.opt), left: T.left || '',
    buttons: [{ t: '취소' }, { t: T.ok, c: 'pri', f: T.run }],
    init: () => { const c = $('#modal .c'); c.oninput = upd; c.onchange = upd; T.init && T.init(upd); upd(); if (T.off) $('#db1').disabled = true; },
  });
}
export { B, bytesText, $$, targets };
