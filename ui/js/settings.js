// 설정, 단축키 도움말, 릴리스 목록, 테마
import { $, $$, esc, num } from './util.js';
import { S, D, hooks } from './state.js';
import { inv, errText } from './api.js';
import { toast, openDlg, closeDlg } from './kit.js';
import { ic } from './icons.js';
import { loadVault, vaultClear, CARRY } from './sign.js';
import { setExternal, ENGINES, engineDetailHTML, bindEngineDetail, saveOcrSettings, loadEngines, ocrConf } from './ocr.js';
import { checkUpdate, unavailableText, toggleUpdate } from './update.js';
import { dlgSelfCheck } from './diag.js';

const mq = matchMedia('(prefers-color-scheme: dark)');
export function applyTheme() {
  const t = S.settings.theme, dark = t === 'dark' || (t === 'system' && mq.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
  const b = document.querySelector('[data-act="toggleTheme"]');
  if (b) { b.innerHTML = ic(dark ? 'sun' : 'moon'); b.dataset.tip = themeTip(); b.setAttribute('aria-label', themeTip()); }
}
export const themeTip = () => (document.documentElement.dataset.theme === 'dark' ? '밝은 화면으로' : '어두운 화면으로');
export async function toggleTheme() {
  S.settings.theme = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
  applyTheme(); await saveSettings();
}
mq.addEventListener('change', () => { if (S.settings.theme === 'system') applyTheme(); });
export async function saveSettings() { try { S.settings = await inv('settings_set', { settings: S.settings }); } catch (e) { toast(errText(e)); } }

export function privacy() {
  if (S.ocr.external) return { warn: true, short: '외부 OCR 켜짐', long: '외부 OCR 사용이 켜져 있습니다. OCR을 실행하고 확인하면 고른 쪽이 PC 밖으로 전송됩니다. 그 밖의 작업은 이 PC에서 처리합니다.' };
  return { warn: false, short: '내 PC에서만 처리', long: '문서와 서명은 전송하지 않습니다. 네트워크는 업데이트 확인과 내려받기에만 씁니다.' };
}
export function dlgHelp() {
  const g = [
    ['파일', [['열기', 'Ctrl+O'], ['새 파일로 저장', 'Ctrl+S'], ['인쇄', 'Ctrl+P'], ['탭 닫기', 'Ctrl+W'], ['다음 / 이전 탭', 'Ctrl+Tab / +Shift'], ['되돌리기 / 다시 실행', 'Ctrl+Z / Ctrl+Y']]],
    ['화면', [['보기·정리·마스킹·서명·삽입', 'F5 ~ F9'], ['왼쪽 패널', 'F4'], ['전체 화면', 'F11'], ['도움말', 'F1 또는 ?']]],
    ['보기', [['확대 / 축소 / 100%', 'Ctrl + / - / 0'], ['확대·축소', 'Ctrl+휠'], ['본문 검색', 'Ctrl+F'], ['다음 / 이전 결과', 'Enter / Shift+Enter'], ['쪽 번호로 이동', 'Ctrl+G'], ['이전 / 다음 쪽', 'PageUp / PageDown'], ['처음 / 끝', 'Home / End'], ['글자 선택 / 손도구', 'V / H, Space'], ['회전 오른쪽 / 왼쪽', 'R / Shift+R']]],
    ['페이지 정리', [['하나 / 추가 / 범위 선택', '클릭 / Ctrl / Shift'], ['전체 선택 / 해제', 'Ctrl+A / Esc'], ['삭제', 'Delete'], ['복제', 'Ctrl+D'], ['이동하며 선택', '방향키 (+Shift)'], ['쪽 순서 옮기기', 'Alt+방향키'], ['회전', 'R / Shift+R'], ['크게 보기', '더블클릭 / Enter'], ['메뉴', '우클릭 / Shift+F10']]],
    ['썸네일(왼쪽)·페이지 정리에서 쪽 복사', [['하나 / 추가 / 범위 선택', '클릭 / Ctrl / Shift'], ['복사 / 붙여넣기 (다른 탭·다른 창 가능)', 'Ctrl+C / Ctrl+V'], ['붙는 자리', '선택한 쪽 뒤 (선택 없으면 맨 뒤)'], ['캡처한 그림을 쪽 위에 붙이기', '본문에서 Ctrl+V'], ['캡처한 그림을 새 쪽으로 붙이기', '썸네일·페이지 정리에서 Ctrl+V']]],
    ['마스킹·서명·삽입', [['지우기', 'Delete'], ['조금 / 크게 이동', '방향키 / Shift'], ['복제', 'Ctrl+D'], ['선택 해제·끌기 취소', 'Esc']]]];
  openDlg({ title: '단축키', body: `<div class="keys">${g.map(s => `<section><h5>${s[0]}</h5>${s[1].map(k => `<div><span>${k[0]}</span><kbd>${k[1]}</kbd></div>`).join('')}</section>`).join('')}</div>`, left: '<span class="sub">한글 입력 상태에서도 그대로 동작합니다</span>', buttons: [{ t: '닫기', c: 'pri' }] });
}
export async function dlgReleases() {
  closeDlg();
  try { await inv('open_releases_page'); toast('브라우저에서 릴리스 목록을 열었습니다'); } catch (e) { toast(e.code === 'INVALID_ARG' ? unavailableText : errText(e)); }
}
export async function dlgSettings() {
  await loadVault(); await loadEngines();
  const st = S.settings, vn = S.vault.items.length;
  openDlg({
    title: '설정', sm: 1,
    body: `<button class="tg ${st.theme === 'system' ? 'on' : ''}" id="sysTheme" aria-pressed="${st.theme === 'system'}"><span>화면 밝기를 Windows 설정에 맞추기<small>끄면 위쪽의 해·달 버튼으로 고릅니다</small></span></button>
    <h4 style="margin:11px 0 6px">업데이트</h4><button class="tg ${st.checkUpdatesOnStart ? 'on' : ''}" id="au" aria-pressed="${st.checkUpdatesOnStart}"><span>시작할 때 새 버전 확인<small>${st.checkUpdatesOnStart ? '켜짐' : '꺼짐'} · 설치는 항상 버튼을 눌러야 합니다</small></span></button>
    <div class="field"><span>현재 버전 ${esc(S.info.version)} · ${S.info.edition === 'lite' ? '가벼운판' : '표준판'}</span><span class="sp"></span><button id="rels">릴리스 목록</button><button id="chk">업데이트 확인</button></div><div id="chkres" aria-live="polite"></div>
    <h4 style="margin:11px 0 6px">서명 관리</h4><p class="note">${ic('lock')} 저장한 서명·도장 <b id="vcount">${num(vn)}개</b> · 이 PC에만 암호화 저장(Windows 계정에 묶임). 내보내기·동기화 기능은 없습니다.</p>
    <div class="row" style="margin-top:6px"><button id="vman">보관함에서 하나씩 삭제</button><button class="danger" id="vall" ${vn ? '' : 'disabled'}>모두 삭제</button></div><p class="sub">${CARRY}</p>
    <h4 style="margin:11px 0 6px">개인정보</h4><p class="note ${privacy().warn ? 'warn' : 'ok'}" id="privnote">${privacy().long} 파일 이름과 사용 기록은 수집하지 않습니다.</p>
    <h4 style="margin:11px 0 6px">문제 해결</h4>
    <div class="field"><span>파일이 열리지 않거나 기능이 막힐 때</span><span class="sp"></span><button id="selfchk">환경 점검</button></div>
    <h4 style="margin:11px 0 6px">OCR 외부 엔진</h4><button class="tg ${S.ocr.external ? 'on' : ''}" id="exs" aria-pressed="${S.ocr.external}"><span>외부 OCR 사용 허용<small>${S.ocr.external ? '켜짐' : '꺼짐'} · 켜도 실행할 때마다 다시 확인합니다 · 앱을 닫으면 다시 꺼집니다</small></span></button>
    <div class="field" style="margin-top:8px"><label for="oeng">기본 OCR 엔진</label><select id="oeng">${Object.entries(ENGINES).map(([k, n]) => `<option value="${k}" ${ocrConf().engine === k ? 'selected' : ''} ${(k === 'claude' || k === 'codex') && !S.ocr.external ? 'disabled' : ''}>${n}</option>`).join('')}</select></div><div id="engd"></div>`,
    buttons: [{ t: '닫기', c: 'pri' }],
    init: () => {
      const eng = () => { $('#engd').innerHTML = engineDetailHTML(ocrConf().engine); bindEngineDetail(ocrConf().engine); };
      eng();
      $('#oeng').onchange = e => { ocrConf().engine = e.target.value; eng(); saveOcrSettings(); };
      $('#sysTheme').onclick = async e => { const b = e.currentTarget, on = S.settings.theme !== 'system'; S.settings.theme = on ? 'system' : document.documentElement.dataset.theme; applyTheme(); b.classList.toggle('on', on); b.setAttribute('aria-pressed', on); await saveSettings(); };
      $('#au').onclick = async () => { S.settings.checkUpdatesOnStart = !S.settings.checkUpdatesOnStart; const b = $('#au'), on = S.settings.checkUpdatesOnStart; b.classList.toggle('on', on); b.setAttribute('aria-pressed', on); b.querySelector('small').textContent = (on ? '켜짐' : '꺼짐') + ' · 설치는 항상 버튼을 눌러야 합니다'; await saveSettings(); hooks.renderStatus(); };
      $('#chk').onclick = async () => {
        $('#chkres').innerHTML = '<p class="sub">확인하는 중…</p>';
        const r = await checkUpdate(true), box = $('#chkres'); if (!box) return;
        if (r?.error) box.innerHTML = `<p class="note ${r.error === unavailableText ? '' : 'warn'}" style="user-select:text">${esc(r.error)}</p>`;
        else if (r?.available) { box.innerHTML = `<p class="note">새 버전 <b>${esc(r.version)}</b>이 있습니다. <button id="goup" style="margin-left:6px">보기</button></p>`; $('#goup').onclick = () => { closeDlg(); S.update.open = true; hooks.renderUpdate(); }; }
        else if (r) box.innerHTML = `<p class="note ok">최신 버전입니다. <span class="sub">(확인 ${(r.elapsedMs / 1000).toFixed(1)}초)</span></p>`;
        else box.innerHTML = '<p class="note warn">확인하지 못했습니다. 잠시 뒤 다시 눌러 주세요.</p>';
      };
      $('#exs').onclick = async () => { await setExternal(!S.ocr.external); closeDlg(); dlgSettings(); };
      $('#rels').onclick = dlgReleases;
      $('#selfchk').onclick = () => { closeDlg(); dlgSelfCheck(); };
      $('#vman').onclick = () => { closeDlg(); if (!D()) { toast('문서를 연 뒤 서명·도장 화면에서 지울 수 있습니다'); return; } hooks.setMode('sign'); };
      $('#vall').onclick = () => { closeDlg(); vaultClear(); };
      hooks.refreshSettingsView = () => { if ($('#vcount')) { $('#vcount').textContent = num(S.vault.items.length) + '개'; $('#vall').disabled = !S.vault.items.length; } };
    },
  });
}
export { toggleUpdate };
