// 열기 실패 화면과 환경 점검 화면: "왜 안 열리는지 / 어디서 막히는지"를 보여 주고 복사할 수 있게 한다.
import { esc, baseName } from './util.js';
import { S } from './state.js';
import { inv, errText } from './api.js';
import { openDlg, closeDlg, toast } from './kit.js';

export async function copyText(t) {
  try { await navigator.clipboard.writeText(t); return true; } catch { /* 아래로 */ }
  try {
    const a = document.createElement('textarea'); a.value = t; a.style.cssText = 'position:fixed;left:-999px;top:0'; document.body.appendChild(a); a.select();
    const ok = document.execCommand('copy'); a.remove(); return ok;
  } catch { return false; }
}

const HINT = {
  NOT_PDF: '같은 파일을 메모장으로 열었을 때 맨 앞이 %PDF- 가 아니면 PDF가 아니거나 문서 보안(DRM)으로 암호화된 파일입니다. 보안이 풀린 파일을 받아야 하거나, 보안팀에 이 프로그램을 허용 프로그램으로 등록해 달라고 요청해야 합니다(아래 "보안팀 요청 문구 복사").',
  QPDF_BLOCKED: '보안 프로그램이 복구 도구(qpdf.exe)의 실행을 막았을 수 있습니다. 아래 "환경 점검"의 첫 줄(앱 실행 파일 위치)과 qpdf 위치를 보안 담당자에게 허용 요청하세요.',
  CORRUPT: '같은 파일이 Edge나 Chrome에서 열린다면 아래 진단 내용을 알려 주세요. 원인을 좁히는 데 쓰입니다.',
  UNSUPPORTED_SECURITY: '문서 보안 프로그램이 건 암호화일 수 있습니다. 보안이 풀린 파일을 받아야 합니다.',
  IO: '파일이 다른 프로그램에서 열려 있거나 보안 프로그램이 읽기를 막았을 수 있습니다. 파일을 다른 폴더로 복사한 뒤 다시 열어 보세요.',
};

/** 보안팀에 "허용 프로그램으로 등록해 달라"고 요청할 때 붙여 넣을 문구 */
export function securityRequestText(files = []) {
  const i = S.info;
  return [
    '[문서 보안(DRM) 허용 프로그램 등록 요청]',
    `프로그램: 모두의 PDF (무료, 오픈소스 MIT) 버전 ${i.version || ''}`,
    `실행 파일: ${i.exe || '(알 수 없음)'}`,
    i.python ? `호환 읽기용 보조 프로그램: ${i.python} (Python 공식 embeddable 배포판)` : '',
    '용도: PDF 보기·합치기·나누기·개인정보 가리기(마스킹). 문서와 서명은 PC 밖으로 보내지 않고, 네트워크는 업데이트 확인(github.com)에만 씁니다.',
    files.length ? `열리지 않은 파일: ${files.map(baseName).join(', ')}` : '',
    '현상: 위 프로그램이 문서 보안으로 암호화된 PDF를 복호화된 상태로 읽지 못합니다.',
    '요청: 위 프로그램을 허용 프로그램으로 등록해 주세요. 등록 기준(파일 이름·경로·해시·서명)과, 버전이 바뀔 때 다시 등록해야 하는지도 알려 주세요.',
  ].filter(Boolean).join('\n');
}
export async function copySecurityRequest(files = []) {
  toast((await copyText(securityRequestText(files))) ? '보안팀 요청 문구를 복사했습니다' : '복사하지 못했습니다');
}

const failText = list => list.map(f => [`파일: ${baseName(f.path)}`, `코드: ${f.code}`, f.message, f.detail || ''].filter(Boolean).join('\n')).join('\n\n') + `\n\n앱 ${S.info.version || ''} / ${S.info.os || ''}`;

/** 열지 못한 파일(암호 요구 제외) 목록을 한 번에 보여 준다 */
export function openFailDlg(list) {
  const body = list.map(f => `<div style="margin-bottom:12px"><p style="margin:0 0 4px"><b>${esc(baseName(f.path))}</b></p><p style="margin:0 0 6px">${esc(f.message)}</p>${f.detail ? `<pre class="diag" data-diag>${esc(f.detail)}</pre>` : ''}${HINT[f.code] ? `<p class="sub">${esc(HINT[f.code])}</p>` : ''}</div>`).join('');
  return openDlg({
    title: '파일을 열지 못했습니다', body, sticky: false,
    buttons: [
      { t: '진단 복사', f: async () => { toast((await copyText(failText(list))) ? '진단 내용을 복사했습니다' : '복사하지 못했습니다. 화면의 글자를 직접 선택해 복사하세요'); } },
      ...(list.some(f => ['NOT_PDF', 'QPDF_BLOCKED', 'UNSUPPORTED_SECURITY'].includes(f.code)) ? [{ t: '보안팀 요청 문구 복사', f: () => copySecurityRequest(list.map(f => f.path)) }] : []),
      { t: '환경 점검', f: () => { closeDlg(); dlgSelfCheck(); } },
      { t: '닫기', c: 'pri' },
    ],
  });
}

export async function dlgSelfCheck() {
  let items;
  toast('점검하는 중입니다(네트워크 확인에 몇 초 걸릴 수 있습니다)');
  try { items = await inv('self_check'); } catch (e) { toast(errText(e)); return; }
  const NET = i => i.name.startsWith('업데이트용');
  const bad = items.filter(i => !i.ok && !NET(i)), netBad = items.filter(i => !i.ok && NET(i));
  const text = `모두의 PDF ${S.info.version || ''} / ${S.info.os || ''}\n` + items.map(i => `[${i.ok ? '통과' : '막힘'}] ${i.name}: ${i.detail}`).join('\n');
  const rows = items.map(i => `<div class="chk ${i.ok ? 'ok' : 'bad'}"><b>${i.ok ? '통과' : '막힘'}</b><span><span class="n">${esc(i.name)}</span><br><span class="sub" style="user-select:text">${esc(i.detail)}</span></span></div>`).join('');
  const sum = bad.length
    ? `<p class="note warn">막힌 항목이 ${bad.length}개 있습니다. 보안 프로그램이나 폴더 권한 때문일 수 있으니 이 결과를 복사해 보안 담당자에게 전달하세요.</p>`
    : '<p class="note ok">앱에 필요한 구성 요소가 모두 정상입니다. 열리지 않는 파일이 있다면 그 파일 자체의 문제입니다(열기 실패 화면의 진단을 확인하세요).</p>';
  const netNote = netBad.length ? `<p class="note warn">업데이트용 접속 확인에서 막힌 항목이 ${netBad.length}개 있습니다. PDF 열기와는 무관하고 자동 업데이트만 영향을 받습니다. 급하면 설정의 "릴리스 목록"으로 브라우저에서 설치 파일을 받아 설치할 수 있습니다.</p>` : '';
  return openDlg({
    title: '환경 점검', body: sum + netNote + rows,
    buttons: [{ t: '결과 복사', f: async () => { toast((await copyText(text)) ? '점검 결과를 복사했습니다' : '복사하지 못했습니다. 화면의 글자를 직접 선택해 복사하세요'); } }, { t: '닫기', c: 'pri' }],
  });
}
