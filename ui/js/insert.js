// 삽입: 글자·이미지·메모·형광펜·날짜·체크·워터마크·쪽 번호를 한곳에서 넣는다
import { esc } from './util.js';
import { S, findOverlay } from './state.js';
import { B } from './icons.js';
import { setTextStyle } from './edit.js';

const SIZES = [8, 10, 12, 14, 18, 24, 32, 48];
const COLORS = [['#000000', '검정'], ['#0a5fd6', '파랑'], ['#c4141b', '빨강'], ['#ffffff', '흰색']];
const btn = (act, label, o = {}) => B(act, { t: label, c: 'full', ...o });

function selected(f) {
  if (!f || f.o.type === 'mask') return '<p class="sub">쪽 위의 항목을 누르면 옮기거나 크기를 바꿀 수 있습니다.</p>';
  const o = f.o;
  const text = o.type === 'text' ? `<div class="field"><label for="tsz">글자 크기</label><select id="tsz" data-txt="fontSizePt">${[...new Set([...SIZES, Math.round(o.fontSizePt)])].sort((a, b) => a - b).map(n => `<option value="${n}" ${Math.round(o.fontSizePt) === n ? 'selected' : ''}>${n} pt</option>`).join('')}</select></div>
    <div class="field"><label for="tco">글자 색</label><select id="tco" data-txt="color">${COLORS.map(([c, n]) => `<option value="${c}" ${String(o.color).toLowerCase() === c ? 'selected' : ''}>${n}</option>`).join('')}</select></div>
    <label class="field"><input type="checkbox" data-txt="bold" ${o.bold ? 'checked' : ''}> <span>굵게</span></label>
    <p class="sub">더블클릭하면 글자를 고칩니다. 내용: ${esc(o.text)}</p>` : '';
  return `${text}<div class="row">${B('everyPage', { t: '모든 쪽에 넣기', c: '' })}${B('delObj', { t: '지우기', c: 'danger' })}</div>`;
}

export function insertInspector() {
  const f = S.sel && findOverlay(), on = !!(f && f.o.type !== 'mask'), box = `<h4>선택한 항목</h4>${selected(f)}`;   // 고른 것이 있으면 맨 위에
  return `${on ? box : ''}<h4>글자</h4>${btn('addText', '글자 입력', { i: 'text', c: 'pri full' })}<p class="sub">누른 뒤 쪽을 클릭하면 그 자리에서 입력합니다.</p>
  <h4>그림·표시</h4>${btn('runTool', '이미지 넣기', { i: 'img', arg: 'image' })}${btn('addMark', '형광펜', { arg: 'highlight' })}${btn('runTool', '메모', { arg: 'note' })}${btn('addMark', '오늘 날짜', { arg: 'date' })}${btn('addMark', '체크 표시', { arg: 'check' })}
  <h4>모든 쪽에</h4>${btn('runTool', '워터마크', { arg: 'watermark' })}${btn('runTool', '쪽 번호', { arg: 'pagenum' })}
  ${on ? '' : box}`;
}

document.addEventListener('change', e => {
  const k = e.target.dataset?.txt; if (!k) return;
  setTextStyle({ [k]: k === 'bold' ? e.target.checked : k === 'fontSizePt' ? +e.target.value : e.target.value });
});
