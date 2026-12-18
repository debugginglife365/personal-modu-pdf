// 글자 인식(OCR): 엔진 선택 -> 계획(아무것도 보내지 않음) -> 외부면 경고·확인 -> 실행 -> 결과 저장
// 외부 엔진은 기본 꺼짐이고, 켜도 실행할 때마다 다시 확인한다. Claude 구독 로그인 방식은 없다. API 키는 메모리에만.
import { $, $$, esc, num, stem } from './util.js';
import { S, D, hooks, vis, curIndex } from './state.js';
import { inv, errText } from './api.js';
import { toast, openDlg, closeDlg, radios, val, errorDlg, sel1 } from './kit.js';
import { thumbHTML, lazyThumbs } from './thumbs.js';
import { runProgress } from './progress.js';
import { mutate } from './docs.js';

export const ENGINES = { windows: 'Windows 내장 OCR', local_http: '내 로컬 모델 (Ollama 등)', claude: 'Claude API 키', codex: 'Codex CLI' };
const EXTERNAL = new Set(['claude', 'codex']);
export const isLocalAddr = a => /^(https?:\/\/)?(localhost|127\.0\.0\.1|\[::1\])(:\d+)?(\/.*)?$/i.test(String(a).trim());
export const engineExternal = (e, addr) => EXTERNAL.has(e) || (e === 'local_http' && !isLocalAddr(addr));
export const ocrConf = () => S.settings.ocr;

export async function loadEngines() { try { S.ocr.engines = await inv('ocr_engines'); } catch { S.ocr.engines = []; } }
const status = e => S.ocr.engines.find(x => x.engine === e) || { engine: e, available: true, external: EXTERNAL.has(e) };
export async function saveOcrSettings() { try { S.settings = await inv('settings_set', { settings: S.settings }); } catch { /* 저장 실패는 조용히 */ } }
export async function setExternal(on) {
  S.ocr.external = on;
  if (!on) { S.ocr.keySet = false; inv('ocr_clear_api_key').catch(() => {}); if (engineExternal(ocrConf().engine, ocrConf().localBaseUrl)) { ocrConf().engine = 'windows'; saveOcrSettings(); } }
  hooks.renderTitle(); if (!D() || S.mode === 'tools') hooks.renderStage();
}
/** 엔진별 설정 칸(OCR 창과 설정 창이 함께 쓴다) */
export function engineDetailHTML(e) {
  const c = ocrConf(), st = status(e);
  if (e === 'windows') return `<p class="note ${st.available ? 'ok' : 'warn'}">${st.available ? '이 PC에서 처리합니다. 문서가 밖으로 나가지 않습니다.<br>한글 언어 팩이 필요합니다.' : esc(st.reason || '사용할 수 없습니다')}</p>`;
  if (e === 'local_http') return `<div class="field"><label for="addr">모델 주소</label><input type="text" id="addr" value="${esc(c.localBaseUrl)}"></div><div class="field"><label for="lmodel">모델 이름</label><input type="text" id="lmodel" value="${esc(c.localModel)}" placeholder="예: llava"></div><div id="addrnote"></div>`;
  if (e === 'claude') return `<div class="field"><label for="key">API 키</label><input type="password" id="key" placeholder="${S.ocr.keySet ? '입력됨 (메모리에만 있음)' : 'sk-ant-… (내 키)'}" autocomplete="off"></div><div class="field"><label for="cmodel">모델</label><input type="text" id="cmodel" value="${esc(c.claudeModel)}"></div><p class="note warn">사용량만큼 요금이 나옵니다. 키는 이 PC의 메모리에만 두고 앱을 닫으면 사라집니다(파일·설정에 저장하지 않음). 문서 이미지가 Anthropic으로 전송됩니다.</p>`;
  if (e === 'codex') return `<p class="note warn">이 PC에 설치하고 로그인해 둔 공식 Codex CLI를 호출합니다. 앱은 로그인 정보를 보지 않습니다. 구독 사용 한도가 소모되고 문서 이미지가 외부로 전송될 수 있습니다.<br>상태: ${st.available ? '설치 확인됨' : esc(st.reason || '찾지 못함')}</p>`;
  return '';
}
export function bindEngineDetail(e, onChange) {
  const c = ocrConf();
  const note = () => { const n = $('#addrnote'); if (!n) return; const loc = isLocalAddr(c.localBaseUrl); n.innerHTML = loc ? '<p class="note ok">이 PC 주소입니다. 문서가 밖으로 나가지 않습니다.</p>' : `<p class="note warn">이 PC 주소가 아닙니다. 문서가 네트워크로 전송됩니다.${S.ocr.external ? '' : ' 실행하려면 "외부 OCR 사용 허용"을 켜 주세요.'}</p>`; onChange && onChange(); };
  if (e === 'local_http') { $('#addr').oninput = ev => { c.localBaseUrl = ev.target.value; note(); }; $('#lmodel').oninput = ev => { c.localModel = ev.target.value; }; note(); }
  if (e === 'claude') { $('#cmodel').oninput = ev => { c.claudeModel = ev.target.value; }; }
}
async function pushKey() {
  const k = $('#key')?.value.trim();
  if (k) { await inv('ocr_set_api_key', { apiKey: k }); S.ocr.keySet = true; $('#key').value = ''; }
}

export async function dlgOcr() {
  const d = D(); if (!d) { toast('먼저 문서를 열어 주세요'); return; }
  const v = vis(d); if (!v.length) return;
  await loadEngines();
  let scans = new Set(); try { scans = new Set((await inv('scan_text_layers', { docId: d.id })).filter(x => !x.hasText).map(x => x.pageId)); } catch { /* 모름 */ }
  const c = ocrConf(); if (EXTERNAL.has(c.engine) && !S.ocr.external) c.engine = 'windows';
  if (c.engine === 'windows' && !status('windows').available) c.engine = 'local_http';   // 이 PC에서 쓸 수 없으면 로컬 모델로
  const opt = (e, desc, off, why) => `<label class="opt ${off ? 'off' : ''}"><input type="radio" name="eng" value="${e}" ${c.engine === e ? 'checked' : ''} ${off ? 'disabled' : ''}><span><b>${ENGINES[e]}</b><br><span class="sub">${off && why ? esc(why) : desc}</span></span></label>`;
  const stWin = status('windows'), stCx = status('codex');
  const paint = () => {
    $('#engd').innerHTML = engineDetailHTML(c.engine); bindEngineDetail(c.engine, upBtn);
    $('#opt-lang').style.display = c.engine === 'windows' ? '' : 'none';
    upBtn();
  };
  const upBtn = () => {
    const ext = engineExternal(c.engine, c.localBaseUrl);
    $('#db1').textContent = ext ? '다음: 보낼 쪽 확인' : '실행';
    $('#db1').disabled = (ext && !S.ocr.external) || (c.engine === 'windows' && !stWin.available) || (c.engine === 'codex' && !stCx.available);
  };
  const scope = () => $('#oscope').value;
  const pagesFor = () => (scope() === 'cur' ? [v[curIndex(d)]] : scope() === 'all' ? v : (v.filter(p => scans.has(p.id)).length ? v.filter(p => scans.has(p.id)) : [v[curIndex(d)]]));
  openDlg({
    title: '글자 인식(OCR)',
    body: `<div class="two"><div><div class="sub" style="margin-bottom:4px">엔진</div>${opt('windows', '기본 · 오프라인', !stWin.available, stWin.reason)}${opt('local_http', 'Ollama 등 · GPU 또는 CPU는 그쪽 설정을 따름')}
    <button class="tg ${S.ocr.external ? 'on' : ''}" id="ex" aria-pressed="${S.ocr.external}" style="margin-top:4px"><span>외부 OCR 사용 허용<small>${S.ocr.external ? '켜짐 · 실행할 때마다 다시 확인' : '꺼짐 (기본)'}</small></span></button>
    ${opt('claude', '외부 전송 · 요금 발생', !S.ocr.external, '위의 "외부 OCR 사용 허용"을 켜면 고를 수 있습니다')}${opt('codex', '외부 전송 · 구독 한도 소모', !S.ocr.external || !stCx.available, !S.ocr.external ? '위의 "외부 OCR 사용 허용"을 켜면 고를 수 있습니다' : stCx.reason)}</div>
    <div><div id="engd"></div><div id="opt-lang">${sel1('olang', '언어', [['ko', '한국어 (영어 포함)'], ['en', '영어']], 'ko')}</div>${sel1('oscope', '대상 쪽', [['scan', `스캔 그림 쪽 ${num(v.filter(p => scans.has(p.id)).length)}개`], ['cur', `현재 쪽 (${curIndex(d) + 1})`], ['all', `전체 ${num(v.length)}쪽`]], v.some(p => scans.has(p.id)) ? 'scan' : 'cur')}<p class="sub">스캔 그림 쪽 ${num(v.filter(p => scans.has(p.id)).length)}개 / 전체 ${num(v.length)}쪽</p></div></div>`,
    buttons: [{ t: '취소' }, { t: '실행', c: 'pri', f: async () => {
      try {
        await pushKey(); saveOcrSettings();
        if (c.engine === 'claude' && !S.ocr.keySet) { toast('Claude API 키를 먼저 넣어 주세요'); $('#key')?.focus(); return; }
        if (c.engine === 'local_http' && !c.localModel.trim()) { toast('모델 이름을 넣어 주세요'); $('#lmodel')?.focus(); return; }
        const pgs = pagesFor(), lang = $('#olang')?.value || 'ko', conf = configOf(c, lang);
        const plan = await inv('ocr_plan', { docId: d.id, pageIds: pgs.map(p => p.id), config: conf, dpi: 200 });
        closeDlg();
        if (plan.external) dlgOcrSend(d, plan, conf); else runOcr(d, plan, false);
      } catch (e) { errorDlg('글자 인식을 시작하지 못했습니다', errText(e)); }
    } }],
    init: () => {
      $('#modal .c').onchange = ev => { if (ev.target.name === 'eng') { c.engine = ev.target.value; paint(); } };
      $('#ex').onclick = async () => { await setExternal(!S.ocr.external); closeDlg(); dlgOcr(); };
      paint();
    },
  });
}
function configOf(c, lang) {
  if (c.engine === 'windows') return { engine: 'windows', lang };
  if (c.engine === 'local_http') return { engine: 'local_http', baseUrl: c.localBaseUrl.trim(), model: c.localModel.trim() };
  if (c.engine === 'claude') return { engine: 'claude', model: c.claudeModel.trim() || undefined };
  return { engine: 'codex' };
}
/** 외부 전송 전 확인: 실행할 때마다 연다 */
function dlgOcrSend(d, plan, conf) {
  const v = vis(d), pick = new Set(plan.pageIds);
  const paint = () => {
    $('#pp').innerHTML = v.map((p, i) => `<button class="${pick.has(p.id) ? 'on' : ''}" data-pk="${p.id}" aria-pressed="${pick.has(p.id)}">${thumbHTML(d, p, 62, 88)}<span>${i + 1}쪽</span></button>`).join('');
    lazyThumbs($('#pp'), $('#modal .c'));
    $('#db2').textContent = `${num(pick.size)}쪽 보내고 실행`; $('#db2').disabled = !pick.size; $('#cnt').textContent = num(pick.size);
  };
  openDlg({
    title: '문서를 밖으로 보냅니다',
    body: `<div class="note warn" id="extwarn"><b>요금이 발생하거나 사용 한도가 소모될 수 있고, 중요정보가 유출될 수 있습니다.</b><br>받는 곳: ${esc(plan.destination)}. 보낸 뒤에는 이 앱에서 되돌리거나 삭제할 수 없습니다.${plan.warnings.length ? `<ul>${plan.warnings.map(w => `<li>${esc(w)}</li>`).join('')}</ul>` : ''}</div>
    <p><b>보낼 쪽 <span id="cnt"></span>개</b> <span class="sub">· 진한 상자만 보냅니다. 화면의 가림 상자는 그림에 합쳐서 보냅니다.</span></p><div class="pgpick" id="pp"></div>`,
    buttons: [{ t: '취소' }, { t: '먼저 마스킹', f: () => { closeDlg(); hooks.setMode('mask'); toast('가린 뒤 OCR을 다시 실행해 주세요'); } }, { t: '보내고 실행', c: 'pri', f: async () => {
      try {
        const ids = v.filter(p => pick.has(p.id)).map(p => p.id);
        const pl = await inv('ocr_plan', { docId: d.id, pageIds: ids, config: conf, dpi: 200 });
        closeDlg(); runOcr(d, pl, true);
      } catch (e) { errorDlg('글자 인식을 시작하지 못했습니다', errText(e)); }
    } }],
    init: () => { $('#pp').onclick = e => { const b = e.target.closest('[data-pk]'); if (!b) return; const id = +b.dataset.pk; pick.has(id) ? pick.delete(id) : pick.add(id); paint(); }; paint(); $('#db0').focus(); },
  });
}
let ocrProg = null;
export const onOcrProgress = p => { ocrProg && ocrProg(p); };
async function runOcr(d, plan, confirmed) {
  const end = runProgress('글자를 읽는 중', `${num(plan.pageIds.length)}쪽 · ${ENGINES[ocrConf().engine] || ''}`, ['ocr']);
  ocrProg = p => { const e = $('#pg'); if (e && p.total) e.style.width = Math.min(100, (p.done / p.total) * 100) + '%'; };
  try {
    const r = await inv('ocr_run', { planId: plan.planId, confirmed });
    ocrProg = null; end(); resultDlg(d, r);
  } catch (e) { ocrProg = null; end(); errorDlg('글자 인식에 실패했습니다', errText(e), e.code === 'OCR_LANG_MISSING' ? 'Windows 설정에서 한국어 언어 팩(OCR 포함)을 설치해 주세요.' : null); }
}
function resultDlg(d, r) {
  const v = vis(d), words = r.pages.length && r.pages.every(p => p.words && p.words.length), chars = r.pages.reduce((a, p) => a + p.text.length, 0);
  const first = r.pages.find(p => p.text.trim());
  openDlg({
    title: '글자 인식 완료', sm: 1, onclose: () => { inv('ocr_discard', { resultId: r.resultId }).catch(() => {}); },
    body: `<p><b>${num(r.pages.length)}쪽</b>에서 글자 ${num(chars)}자를 읽었습니다.${r.failures.length ? ` <span style="color:var(--red)">${num(r.failures.length)}쪽은 실패했습니다.</span>` : ''}</p>${r.failures.length ? `<ul>${r.failures.slice(0, 5).map(f => `<li>${v.findIndex(p => p.id === f.pageId) + 1}쪽: ${esc(f.message)}</li>`).join('')}</ul>` : ''}
    ${first ? `<div class="preview" style="height:160px;user-select:text"><pre style="white-space:pre-wrap;margin:0;font:12px/1.5 inherit">${esc(first.text.slice(0, 1200))}</pre></div>` : '<p class="note warn">읽은 글자가 없습니다.</p>'}
    <p class="sub">${words ? '"이 문서에 적용"은 원본 쪽은 그대로 두고 보이지 않는 글자 층만 얹습니다. 바로 글자를 선택·검색할 수 있고, 평소처럼 저장하면 파일에 들어갑니다. ' : ''}저장하기 전에는 결과가 이 앱의 메모리에만 있습니다.</p>`,
    buttons: [{ t: '닫기' }, { t: '글자만 저장 (txt)', f: async () => { const p = await inv('pick_save_path', { suggestedName: stem(d.st.name) + '_OCR.txt', ext: 'txt' }).catch(() => null); if (!p) return; try { await inv('ocr_save_text', { resultId: r.resultId, path: p }); toast('텍스트 파일을 저장했습니다'); } catch (e) { errorDlg('저장하지 못했습니다', errText(e)); } } },
      ...(words ? [{ t: '이 문서에 적용', c: 'pri', f: async () => {
        const ap = await mutate(d, 'ocr_apply', { resultId: r.resultId }); if (!ap) return;
        closeDlg(); toast(`${num(ap.applied)}쪽에 글자 층을 얹었습니다. 이제 글자를 선택·검색할 수 있습니다${ap.skipped ? ` (이미 글자가 있는 ${num(ap.skipped)}쪽은 건너뜀)` : ''}`, '되돌리기', () => hooks.undo());
      } }, { t: '검색 가능한 새 PDF', f: async () => { const p = await inv('pick_save_path', { suggestedName: stem(d.st.name) + '_검색가능.pdf', ext: 'pdf' }).catch(() => null); if (!p) return; const end = runProgress('PDF를 만드는 중', '쪽을 그림으로 다시 만들고 글자층을 입힙니다…', ['ocr']); try { const sr = await inv('ocr_save_searchable_pdf', { resultId: r.resultId, docId: d.id, path: p, dpi: 200 }); end(); toast(`검색 가능한 PDF를 저장했습니다 (${num(sr.pages)}쪽)`); } catch (e) { end(); errorDlg('저장하지 못했습니다', errText(e)); } } }] : [])],
  });
}
export { radios, val };
