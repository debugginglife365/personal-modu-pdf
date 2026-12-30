// Linux: Windows 이름이 들어간 안내를 Linux에서 실제로 쓰는 것으로 바꿔 보여 준다
window.__TAURI__?.core.invoke('app_info').then(info => {
  if (info?.os !== 'linux') return;
  const pairs = [
    [/Windows 내장 OCR/g, 'Tesseract OCR (이 PC)'],
    [/Windows 설정에서 한국어 언어 팩\(OCR 포함\)을 설치해 주세요\./g, 'sudo apt install tesseract-ocr-kor 로 한국어 자료를 설치해 주세요.'],
    [/Windows 계정에 묶여, 파일을 복사해 가도 다른 PC나 계정에서는 열리지 않습니다/g, '열쇠를 로그인 키링에 두어, 파일만 복사해 가면 열리지 않습니다'],
    [/Windows 계정에 묶임/g, '로그인 키링 사용'], [/Windows 계정에 묶/g, '로그인 키링에 열쇠 보관'],
    [/Windows 설정에 맞추기/g, '시스템 설정에 맞추기'], [/Windows 인쇄 창/g, '인쇄 창'],
    [/한글 언어 팩이 필요합니다/g, '한국어 인식에는 tesseract-ocr-kor를 씁니다(설치할 때 함께 들어옵니다)'],
    [/MS Word로/g, 'LibreOffice로'], [/MS Office/g, 'LibreOffice'], [/탐색기/g, '파일 관리자'],
  ];
  const words = s => pairs.reduce((v, [a, b]) => v.replace(a, b), s);
  const fix = n => {
    if (n.nodeType === 3) { const v = words(n.data); if (v !== n.data) n.data = v; return; }
    if (n.nodeType !== 1) return;
    for (const a of ['title', 'data-tip', 'aria-label']) { const v = n.getAttribute(a); if (v && words(v) !== v) n.setAttribute(a, words(v)); }
    n.childNodes.forEach(fix);
  };
  new MutationObserver(list => list.forEach(m => m.type === 'childList' ? m.addedNodes.forEach(fix) : fix(m.target)))
    .observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['title', 'data-tip', 'aria-label'] });
  fix(document.body);
}).catch(() => {});
