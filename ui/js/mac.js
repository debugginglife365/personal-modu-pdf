// Mac: 단축키와 이름을 Mac식으로 보여 주고, MS Office 변환처럼 없는 기능은 감춘다
if (navigator.platform.startsWith('Mac')) {
  const words = s => s.replace(/Ctrl\s*\+\s*/g, '⌘').replace(/Windows 내장 OCR/g, 'Mac 내장 OCR').replace(/탐색기/g, 'Finder')
    .replace(/Windows 계정에 묶여, 파일을 복사해 가도 다른 PC나 계정에서는 열리지 않습니다/g, '열쇠를 Mac 키체인에 두어, 파일만 복사해 가면 열리지 않습니다')
    .replace(/Windows 계정에 묶임/g, 'Mac 키체인 사용').replace(/Windows 설정에 맞추기/g, 'Mac 설정에 맞추기').replace(/Windows 인쇄 창/g, 'Mac 인쇄 창');
  const fix = n => {
    if (n.nodeType === 3) { const v = words(n.data); if (v !== n.data) n.data = v; return; }
    if (n.nodeType !== 1) return;
    for (const a of ['title', 'data-tip', 'aria-label']) { const v = n.getAttribute(a); if (v && words(v) !== v) n.setAttribute(a, words(v)); }
    n.childNodes.forEach(fix);
  };
  new MutationObserver(list => list.forEach(m => m.type === 'childList' ? m.addedNodes.forEach(fix) : fix(m.target)))
    .observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['title', 'data-tip', 'aria-label'] });
  fix(document.body);
}
