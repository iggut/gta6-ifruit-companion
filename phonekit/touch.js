// SPDX-License-Identifier: GPL-3.0-or-later
// Injected inside the pinned SDK closure to reuse its focus and press paths.
// The renderer keeps this description local, including all labels and values.
const ids = new WeakMap();
let nextElement = 0;
function identity(el) {
  if (!ids.has(el)) ids.set(el, ++nextElement);
  return ids.get(el);
}

function labels(el) {
  return Array.from(el.labels || [], label => {
    const {left,top,width,height} = label.getBoundingClientRect();
    return [identity(label), left, top, width, height, label.innerText];
  });
}

function rangeAxis(el) {
  if (!isRange(el)) return null;
  const style = getComputedStyle(el);
  return [style.writingMode, style.direction];
}

function controls() {
  const rows = all().map(el => {
    const {left,top,width,height} = el.getBoundingClientRect();
    return [identity(el), left, top, width, height, el.outerHTML, el.value, el.checked, labels(el), rangeAxis(el)];
  });
  return JSON.stringify([location.href, rows, ids.get(current)]);
}

function hit(x,y) {
  const el = document.elementFromPoint(x,y);
  const target = el?.closest(FOCUSABLE) || el?.closest('label')?.control;
  if (!target || !all().includes(target) || !scope().contains(el) ||
      target.closest('[inert],[hidden],[aria-hidden=true],[aria-disabled=true],:disabled')) return null;
  for (let e=el; e; e=e.parentElement) {
    if (getComputedStyle(e).opacity === '0') return null;
  }
  return target;
}

function action(el) {
  const clone = el.cloneNode(true);
  clone.classList.remove('pk-focus');
  if (!clone.className) clone.removeAttribute('class');
  return JSON.stringify([clone.outerHTML, el.value, el.checked, labels(el), rangeAxis(el)]);
}

function touch(msg) {
  if (msg.key !== 'tap') {
    if (!['up','down','left','right','a','b'].includes(msg.key)) return false;
    wv.dispatchEvent(new MessageEvent('message', {data:{t:'pad', b:msg.key}}));
    return true;
  }
  const x = msg.x / 2, y = msg.y / 2;
  const target = hit(x,y);
  if (!target) return false;
  const before = action(target);
  if (target !== current) focus(target);
  // Focus listeners may replace a row, change an offer or open a dialog.
  if (target !== current || target !== hit(x,y) || action(target) !== before) return false;
  if (isRange(target)) {
    const r=target.getBoundingClientRect();
    const lo=Number(target.min || 0), hi=Number(target.max || 100);
    const [mode, direction] = rangeAxis(target);
    const along = mode === 'horizontal-tb' ? (x-r.left)/r.width : (y-r.top)/r.height;
    const f = Math.max(0, Math.min(1, along));
    const reversed = (direction === 'rtl') !== (mode === 'sideways-lr');
    target.value = String(lo + (hi-lo) * (reversed ? 1-f : f));
    for(const name of ['input','change']) target.dispatchEvent(new Event(name, {bubbles:true}));
  } else press();
  return true;
}
let published = null;
Object.defineProperty(window, '__ifruit', {value: Object.freeze({
  controls,
  publish: expected => (published = controls() === expected ? expected : null) !== null,
  use: msg => {
    if (published === null || published !== controls()) return false;
    const accepted = touch(msg);
    if (accepted) published = null;
    return accepted;
  }
})});
