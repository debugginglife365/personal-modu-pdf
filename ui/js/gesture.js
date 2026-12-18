// 포인터 끌기 공통(HTML5 드래그는 Windows WebView2에서 동작하지 않으므로 pointer 이벤트로 직접 구현)
let gesture = null;
export const hasGesture = () => !!gesture;
export function cancelGesture() { if (gesture) gesture.cancel(); }
export function track(move, up, cancel) {
  const done = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', upf); removeEventListener('pointercancel', cf); gesture = null; };
  const upf = e => { done(); up && up(e); };
  const cf = () => { done(); cancel && cancel(); };
  gesture = { cancel: cf };
  addEventListener('pointermove', move); addEventListener('pointerup', upf); addEventListener('pointercancel', cf);
}
