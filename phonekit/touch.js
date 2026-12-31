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

function optionEnabled(opt) {
  if (!opt || opt.disabled || opt.hidden || opt.matches(':disabled')) return false;
  if (opt.closest('optgroup[disabled],[inert],[hidden],[aria-hidden=true],[aria-disabled=true]')) return false;
  const style = getComputedStyle(opt);
  return style.display !== 'none' && style.visibility !== 'hidden';
}

function selectState(el) {
  if (!isSelect(el)) return null;
  return [el.selectedIndex, el.size, el.multiple, el.scrollTop,
    Array.from(el.options, opt => [opt.text, optionEnabled(opt), opt.selected])];
}

function detailsState(el) {
  return el && el.tagName === 'SUMMARY' ? Boolean(el.closest('details')?.open) : null;
}

function stepSelect(el, dir, wrap) {
  const opts = [];
  for (let i = 0; i < el.options.length; i++) {
    if (optionEnabled(el.options[i])) opts.push(i);
  }
  if (!opts.length) return false;
  const pos = opts.indexOf(el.selectedIndex);
  let next;
  if (pos === -1) {
    next = dir >= 0
      ? opts.find(i => i > el.selectedIndex) ?? (wrap ? opts[0] : opts[opts.length - 1])
      : [...opts].reverse().find(i => i < el.selectedIndex) ?? (wrap ? opts[opts.length - 1] : opts[0]);
  } else {
    const target = pos + dir;
    next = wrap
      ? opts[(target + opts.length) % opts.length]
      : opts[Math.max(0, Math.min(opts.length - 1, target))];
  }
  if (next === el.selectedIndex) return false;
  el.selectedIndex = next;
  for (const name of ['input', 'change']) el.dispatchEvent(new Event(name, {bubbles: true}));
  return true;
}

function optionIndexAt(el, x, y) {
  let measured = false;
  for (let i = 0; i < el.options.length; i++) {
    const r = el.options[i].getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) continue;
    measured = true;
    if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) return i;
  }
  if (measured) return -1;
  const r = el.getBoundingClientRect();
  const s = getComputedStyle(el);
  const top = r.top + (parseFloat(s.borderTopWidth) || 0) + (parseFloat(s.paddingTop) || 0);
  const bottom = r.bottom - (parseFloat(s.borderBottomWidth) || 0) - (parseFloat(s.paddingBottom) || 0);
  const height = bottom - top;
  if (height <= 0 || y < top || y > bottom) return -1;
  const rows = [];
  for (let i = 0; i < el.options.length; i++) {
    const opt = el.options[i];
    if (opt.hidden || opt.closest('[hidden]') || getComputedStyle(opt).display === 'none' || (opt.parentElement && getComputedStyle(opt.parentElement).display === 'none')) continue;
    rows.push(i);
  }
  const slotHeight = height / Math.max(1, el.size || 4);
  const row = Math.floor((y - top + el.scrollTop) / slotHeight);
  return row >= 0 && row < rows.length ? rows[row] : -1;
}

function tapListbox(el, x, y) {
  const index = optionIndexAt(el, x, y);
  if (index < 0 || !optionEnabled(el.options[index])) return false;
  if (el.multiple) {
    el.options[index].selected = !el.options[index].selected;
  } else {
    if (el.selectedIndex === index) return false;
    el.selectedIndex = index;
  }
  for (const name of ['input', 'change']) el.dispatchEvent(new Event(name, {bubbles: true}));
  return true;
}

function controls() {
  const rows = all().map(el => {
    const {left,top,width,height} = el.getBoundingClientRect();
    return [identity(el), left, top, width, height, el.outerHTML, el.value, el.checked, labels(el), rangeAxis(el), selectState(el), detailsState(el)];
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
  return JSON.stringify([clone.outerHTML, el.value, el.checked, labels(el), rangeAxis(el), selectState(el), detailsState(el)]);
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
  const focused = target === current;
  if (!focused) focus(target);
  // Focus listeners may replace a row, change an offer or open a dialog.
  if (target !== current || target !== hit(x,y) || action(target) !== before) return false;
  if (isSelect(target)) {
    if (target.multiple || target.size > 1) return tapListbox(target, x, y) || !focused;
    if (!focused) return true;
    return stepSelect(target, 1, true);
  }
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
if (wv) {
  wv.addEventListener('message', e => {
    const m = e.data || {};
    if (m.t === 'pad' && !phone.raw && isSelect(current) &&
        (m.b === 'left' || m.b === 'right' || m.b === 'a')) {
      e.stopImmediatePropagation();
      if (m.b === 'a') stepSelect(current, 1, true);
      else stepSelect(current, m.b === 'right' ? 1 : -1, false);
      fire('pad', m.b, !!m.r);
    }
  });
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
