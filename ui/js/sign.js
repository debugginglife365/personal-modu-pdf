// 서명·도장: 보관함(이 PC에만 암호화 저장), 새로 만들기(그리기·사진·글자), 쪽에 넣기
import { $, $$, esc } from './util.js';
import { S, D, hooks, findOverlay } from './state.js';
import { inv, errText, imageUrl, vaultUrl } from './api.js';
import { toast, openDlg, closeDlg, radios, val } from './kit.js';
import { track } from './gesture.js';
import { ic, B } from './icons.js';
import { placeVisible, placeOverlay, armPlace, mk } from './edit.js';
import { toViewFrac } from './viewer.js';
import { pageById } from './state.js';

export const QUICK = [{ id: 'q-date', name: '오늘 날짜', quick: 'date' }, { id: 'q-check', name: '체크 표시', quick: 'check' }];
const CARRY = '서명을 넣은 PDF를 남에게 주면 서명 그림도 함께 전달됩니다.';
export { CARRY };

export async function loadVault() {
  try { S.vault.items = await inv('vault_list'); S.vault.status = await inv('vault_status'); } catch { S.vault.items = []; }
}
const faceHTML = v => (v.quick === 'date' ? `<span style="font-size:13px">${esc(new Date().toLocaleDateString('ko-KR'))}</span>` : v.quick === 'check' ? '<span style="font-size:22px">✔</span>' : `<img src="${vaultUrl(v.id)}" alt="${esc(v.name)}" draggable="false">`);

export function signInspector(d) {
  const f = S.sel && findOverlay(), sel = f && f.o.type !== 'mask';
  const ok = S.vault.status.protected !== false;
  return `<h4>서명·도장 보관함</h4><p class="note ${ok ? 'ok' : 'warn'}" id="securenote">${ic('lock')} ${ok ? '<b>이 PC에만 암호화 저장</b><br>Windows 계정에 묶여, 파일을 복사해 가도 다른 PC나 계정에서는 열리지 않습니다.' : '<b>이 환경에서는 보관함을 쓸 수 없습니다</b><br>서명은 이번 한 번만 넣을 수 있고 저장되지 않습니다.'}</p>
  <div class="vault" style="margin-top:10px">${S.vault.items.map(v => `<div class="cell"><button class="face ${S.vaultSel === v.id ? 'sel' : ''}" data-vault="${esc(v.id)}" data-tip="${esc(v.name)}: 끌어다 놓거나 눌러서 넣기" aria-label="${esc(v.name)} 넣기">${faceHTML(v)}</button><button class="rm" data-act="vaultDel" data-arg="${esc(v.id)}" data-tip="${esc(v.name)} 보관함에서 삭제" aria-label="${esc(v.name)} 삭제">${ic('x')}</button></div>`).join('')}</div>
  ${S.vault.items.length ? '' : '<p class="sub">저장한 서명이 없습니다.</p>'}
  ${B('dlgSign', { i: 'plus', t: '서명·도장 새로 만들기', c: 'pri full' })}${B('vaultClear', { t: '보관함 모두 삭제', c: 'danger full', dis: !S.vault.items.length })}
  <h4>날짜·체크</h4><div class="vault">${QUICK.map(v => `<div class="cell"><button class="face" style="height:36px" data-vault="${v.id}" data-tip="${v.name}" aria-label="${v.name} 넣기">${faceHTML(v)}</button></div>`).join('')}</div>
  <h4>선택한 항목</h4>${sel ? `<div class="row">${B('everyPage', { t: '모든 쪽에 넣기', c: '' })}${B('delObj', { t: '지우기', c: 'danger' })}</div><p class="sub">모서리를 끌면 크기가 바뀝니다. 방향키로 옮깁니다.${f.o.type === 'text' ? ' 더블클릭하면 글자를 고칩니다.' : ''}</p>` : '<p class="sub">쪽 위의 서명을 누르면 옮기거나 크기를 바꿀 수 있습니다.</p>'}
  <p class="note" style="margin-top:14px" id="carrynote">${CARRY}<br>그림 서명·도장은 인증서 전자서명이 아닙니다.</p>`;
}

/* ---------- 보관함 항목 쓰기 ---------- */
export function buildFor(id) {
  if (id === 'q-date') return mk.date();
  if (id === 'q-check') return mk.check();
  const v = S.vault.items.find(x => x.id === id); if (!v) return null;
  return async p => {
    let r;
    try { r = await inv('vault_use', { id }); } catch (e) { toast(errText(e)); return null; }
    return mk.image(r.imageId, r.wPx, r.hPx, v.kind === 'stamp' ? 'stamp' : 'signature', v.kind === 'stamp' ? .12 : .22)(p);
  };
}
async function placeVisibleBy(id) { const b = buildFor(id); if (b) await placeVisible(b); }
/** 보관함 칸을 누르면 놓을 곳을 클릭하게 하고(Enter는 보이는 가운데), 끌면 놓은 곳에 넣는다. Delete가 보관함을 지우지 않도록 포커스는 두지 않는다 */
export function vaultDown(e, btn) {
  const id = btn.dataset.vault, x0 = e.clientX, y0 = e.clientY;
  e.preventDefault(); document.activeElement?.blur?.();
  S.vaultSel = id; $$('[data-vault]').forEach(b => b.classList.toggle('sel', b === btn));
  const name = S.vault.items.find(x => x.id === id)?.name || QUICK.find(x => x.id === id)?.name || '';
  let ghost = null; const clean = () => ghost?.remove();
  track(ev => {
    if (!ghost) { if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < 6) return; ghost = document.createElement('div'); ghost.className = 'ghost-drag'; ghost.textContent = name + ' 놓기'; document.body.append(ghost); }
    ghost.style.left = ev.clientX + 12 + 'px'; ghost.style.top = ev.clientY + 10 + 'px';
  }, async ev => {
    const d = D(); const had = !!ghost; clean();
    if (!had) { const b = buildFor(id); if (b) armPlace(b, name || '항목'); return; }   // 누르기만 하면 놓을 곳을 고르게 한다
    const box = document.elementFromPoint(ev.clientX, ev.clientY)?.closest('.pbox');
    if (!box) { toast('쪽 위에 놓아 주세요'); return; }
    const p = pageById(d, +box.dataset.page), [u, v] = toViewFrac(ev, box), b = buildFor(id); if (!p || !b) return;
    await placeOverlay(d, p, u, v, b);
  }, clean);
}
export async function vaultActivate(id) { await placeVisibleBy(id); }

/* ---------- 삭제(되돌리기 7초) ---------- */
async function pngB64(url) {
  const r = await fetch(url); const b = await r.blob();
  return new Promise((res, rej) => { const fr = new FileReader(); fr.onload = () => res(String(fr.result).split(',')[1]); fr.onerror = rej; fr.readAsDataURL(b); });
}
export async function vaultDel(id) {
  const x = S.vault.items.find(v => v.id === id); if (!x) return;
  let b64 = null; try { b64 = await pngB64(vaultUrl(id)); } catch { /* 복원 불가 */ }
  try { await inv('vault_delete', { id }); } catch (e) { toast(errText(e)); return; }
  S.vaultSel = null; await loadVault(); hooks.renderInsp();
  const t = toast(`보관함에서 '${x.name}'을 삭제했습니다`, b64 ? '되돌리기' : null, async () => { try { await inv('vault_add', { name: x.name, kind: x.kind, dataBase64: b64 }); await loadVault(); hooks.renderInsp(); } catch (e) { toast(errText(e)); } }, 7000);
  t.dataset.vaultundo = 1;
}
export function vaultClear() {
  const n = S.vault.items.length;
  openDlg({ title: '보관함을 모두 삭제할까요?', sm: 1, body: `<p>저장한 서명·도장 <b>${n}개</b>를 이 PC에서 지웁니다. 되돌릴 수 없습니다.</p><p class="sub">이미 PDF에 넣은 서명은 그대로 남습니다.</p>`,
    buttons: [{ t: '취소' }, { t: '모두 삭제', c: 'danger', f: async () => { try { await inv('vault_clear'); } catch (e) { toast(errText(e)); } $$('.toast[data-vaultundo]').forEach(t => t.remove()); S.vaultSel = null; closeDlg(); await loadVault(); hooks.renderInsp(); hooks.refreshSettingsView?.(); toast('보관함을 비웠습니다'); } }] });
}

/* ---------- 새로 만들기 ---------- */
function trimCanvas(c) {
  const x = c.getContext('2d'), w = c.width, h = c.height, a = x.getImageData(0, 0, w, h).data;
  let x0 = w, y0 = h, x1 = -1, y1 = -1;
  for (let y = 0; y < h; y++) for (let xx = 0; xx < w; xx++) if (a[(y * w + xx) * 4 + 3] > 8) { if (xx < x0) x0 = xx; if (xx > x1) x1 = xx; if (y < y0) y0 = y; if (y > y1) y1 = y; }
  if (x1 < 0) return null;
  const m = 6, cw = Math.min(w, x1 - x0 + 1 + m * 2), ch = Math.min(h, y1 - y0 + 1 + m * 2), o = document.createElement('canvas'); o.width = cw; o.height = ch;
  o.getContext('2d').drawImage(c, Math.max(0, x0 - m), Math.max(0, y0 - m), cw, ch, 0, 0, cw, ch); return o;
}
function drawTyped(kind, name) {
  const c = document.createElement('canvas'); c.width = 720; c.height = 300; const x = c.getContext('2d'); x.textAlign = 'center'; x.textBaseline = 'middle';
  if (kind === 'pen') { x.fillStyle = '#14264f'; x.font = `italic 600 130px "Nanum Pen Script","나눔손글씨 펜","Segoe Script","Malgun Gothic",cursive`; x.fillText(name, 360, 150, 680); }
  else {
    const R = 130; x.strokeStyle = '#c8332b'; x.fillStyle = '#c8332b'; x.lineWidth = 12; x.beginPath(); x.arc(360, 150, R, 0, Math.PI * 2); x.stroke();
    x.font = `800 ${name.length > 3 ? 56 : 84}px "Malgun Gothic",serif`; x.fillText(name, 360, 120, 2 * R - 40); x.font = '700 44px "Malgun Gothic",serif'; x.fillText('(인)', 360, 205);
  }
  return c;
}
export function dlgSign() {
  let tab = 'draw', drawn = false, photo = null, keep = S.vault.status.protected !== false;
  const canKeep = S.vault.status.protected !== false;
  const body = () => {
    const b = $('#sb'); drawn = false; photo = null; b.oninput = null;
    if (tab === 'draw') {
      b.innerHTML = `<canvas class="pad" id="pad" width="888" height="340" aria-label="서명을 그리는 곳"></canvas><div class="row" style="justify-content:space-between"><span class="sub">마우스나 펜으로 그려 주세요</span><button id="pc" style="flex:none">지우기</button></div>`;
      const c = $('#pad'), x = c.getContext('2d'); x.lineWidth = 7; x.lineCap = x.lineJoin = 'round'; x.strokeStyle = '#14264f';
      const at = e => { const r = c.getBoundingClientRect(); return [(e.clientX - r.left) * c.width / r.width, (e.clientY - r.top) * c.height / r.height]; };
      c.onpointerdown = e => { e.preventDefault(); x.beginPath(); const [px, py] = at(e); x.moveTo(px, py); x.lineTo(px + .01, py); x.stroke(); drawn = true; track(ev => { x.lineTo(...at(ev)); x.stroke(); }); };
      $('#pc').onclick = () => { x.clearRect(0, 0, c.width, c.height); drawn = false; };
    }
    if (tab === 'photo') {
      b.innerHTML = `<p class="sub">흰 종이에 한 서명·도장 사진을 고르면 흰 배경을 지웁니다.</p><button id="phb">사진 고르기…</button><div id="php" style="margin-top:8px;background:var(--paper);border-radius:12px;height:130px;display:grid;place-items:center"></div>`;
      $('#phb').onclick = async () => {
        try {
          const ps = await inv('pick_open_files', { kind: 'image', multiple: false }); if (!ps.length) return;
          const a = await inv('image_register_file', { path: ps[0] }), r = await inv('image_prepare', { imageId: a.imageId, removeWhite: true, threshold: 225, trim: true });
          photo = r; $('#php').innerHTML = `<img src="${imageUrl(r.imageId)}" alt="" style="max-height:120px;max-width:100%">`;
        } catch (e) { toast(errText(e)); }
      };
    }
    if (tab === 'type') {
      b.innerHTML = `<div class="field"><label for="tn">이름</label><input type="text" id="tn" placeholder="예: 홍길동"></div><div class="row">${radios('st', [['pen', '손글씨 서명'], ['stamp', '둥근 도장']], 'pen')}</div><div id="tp" style="margin-top:6px;background:var(--paper);border-radius:12px;height:110px;display:grid;place-items:center"></div>`;
      const up = () => { const n = $('#tn').value.trim() || ' '; const c = trimCanvas(drawTyped(val('st'), n)); $('#tp').innerHTML = ''; if (c) { c.style.maxHeight = '100px'; c.style.maxWidth = '100%'; $('#tp').append(c); } };
      b.oninput = up; up();
    }
  };
  const paintKeep = () => { const b = $('#keep'); b.classList.toggle('on', keep); b.setAttribute('aria-pressed', keep); b.querySelector('small').textContent = !canKeep ? '이 환경에서는 저장할 수 없습니다 · 이번만 넣습니다' : keep ? '켜짐 · 이 PC에만 암호화 저장 (Windows 계정에 묶임)' : '꺼짐 · 이번 한 번만 넣고 저장하지 않습니다'; $('#db1').textContent = keep ? '보관함에 저장' : '이번만 넣기'; };
  openDlg({
    title: '서명·도장 새로 만들기', sm: 1,
    body: `<div class="seg" id="stabs">${[['draw', '그리기'], ['photo', '사진'], ['type', '글자']].map(x => `<button style="flex:1" data-st="${x[0]}" class="${x[0] === 'draw' ? 'on' : ''}">${x[1]}</button>`).join('')}</div><div id="sb" style="margin-top:10px;min-height:205px"></div><button class="tg" id="keep" style="margin-top:8px" ${canKeep ? '' : 'disabled'}><span>보관함에 저장해 두고 다시 쓰기<small></small></span></button>`,
    buttons: [{ t: '취소' }, { t: '보관함에 저장', c: 'pri', f: async () => {
      let b64 = null, name = '서명', kind = 'signature';
      try {
        if (tab === 'draw' && drawn) { const c = trimCanvas($('#pad')); b64 = c.toDataURL('image/png').split(',')[1]; name = '그린 서명'; }
        if (tab === 'photo' && photo) { b64 = await pngB64(imageUrl(photo.imageId)); name = '사진 서명'; }
        if (tab === 'type' && $('#tn').value.trim()) { const st = val('st'), nm = $('#tn').value.trim(); b64 = trimCanvas(drawTyped(st, nm)).toDataURL('image/png').split(',')[1]; name = nm + (st === 'pen' ? ' 서명' : ' 도장'); kind = st === 'pen' ? 'signature' : 'stamp'; }
        if (!b64) { toast(tab === 'draw' ? '먼저 서명을 그려 주세요' : tab === 'photo' ? '사진을 골라 주세요' : '이름을 입력해 주세요'); return; }
        if (keep && canKeep) {
          const it = await inv('vault_add', { name, kind, dataBase64: b64 }); closeDlg(); await loadVault(); S.vaultSel = it.id; hooks.renderInsp(); toast('보관함에 저장했습니다. 쪽 위로 끌어다 놓으세요');
        } else {
          const r = tab === 'photo' ? photo : await inv('image_register', { dataBase64: b64 });
          closeDlg(); await placeVisible(mk.image(r.imageId, r.wPx, r.hPx, kind, kind === 'stamp' ? .12 : .22)); toast('이번만 넣었습니다. 보관함에는 남지 않습니다');
        }
      } catch (e) { toast(errText(e)); }
    } }],
    init: () => {
      $('#stabs').onclick = e => { const t = e.target.closest('[data-st]'); if (!t) return; tab = t.dataset.st; $$('[data-st]').forEach(x => x.classList.toggle('on', x === t)); body(); };
      $('#keep').onclick = () => { if (!canKeep) return; keep = !keep; paintKeep(); };
      body(); paintKeep();
    },
  });
}
