// Execute the shipped web client with controlled time and synthetic DOM events.
// All WebSocket and HTTP traffic stays in this test process.
const assert = require('node:assert/strict');
const {test} = require('node:test');
const {readFileSync} = require('node:fs');
const vm = require('node:vm');
const html = readFileSync(__dirname + '/ifruit-relay.py', 'utf8');
const source = html.split('<script>')[1].split('</script>')[0];

function page(onRequest) {
  const ids = {}, timers = new Map(), sent = [], requests = [], streams = [];
  let ws, now = 0, seq = 0;
  function element() {
    const classes = new Set();
    return {
      classList: {
        add: name => classes.add(name), remove: name => classes.delete(name),
        toggle: (name, yes) => yes ? classes.add(name) : classes.delete(name)
      },
      get hidden() { return classes.has('hidden'); },
      set src(value) { streams.push(value); },
      addEventListener(type, fn) { this[type] = fn; },
      setPointerCapture() {},
      getBoundingClientRect() { return {left:0, top:0, width:360, height:720}; }
    };
  }
  function schedule(cb, delay) {
    timers.set(++seq, {cb, due:now + delay});
    return seq;
  }
  async function advance(ms) {
    const end = now + ms;
    while (timers.size) {
      const [id, tick] = [...timers].sort((a,b) => a[1].due - b[1].due)[0];
      if (tick.due > end) break;
      timers.delete(id);
      now = tick.due;
      await tick.cb();
    }
    now = end;
  }
  const buttons = {};
  for (const [, btn] of html.matchAll(/<button data-btn="([A-Z]+)">/g)) {
    buttons[btn] = {...element(), dataset:{btn}};
  }
  vm.runInNewContext(source, {
    document:{getElementById:id => ids[id] ??= element(), querySelectorAll:selector => selector === '[data-btn]' ? Object.values(buttons) : []},
    window:element(), location:{hash:'', protocol:'http:', host:'localhost'},
    localStorage:{getItem:() => 'fixture', setItem() {}},
    WebSocket:class {
      constructor() { ws = this; }
      close() { this.readyState = 3; this.onclose?.(); }
      send(message) { sent.push(JSON.parse(message)); }
    },
    fetch:async (url, options) => {
      requests.push({url, options});
      if (onRequest) await onRequest(url);
      return {ok:true, json:async () => ({phone_visible:true})};
    },
    AbortSignal, performance:{now:() => now}, setTimeout:schedule,
    clearTimeout:id => timers.delete(id), requestAnimationFrame:cb => schedule(cb, 16)
  });
  function message(value) { ws.onmessage({data:JSON.stringify(value)}); }
  function open() {
    ws.readyState = 1;
    ws.onopen();
    message({t:'status', phone_visible:true});
    ids.screen.onload();
  }
  return {ids, buttons, advance, open, close:() => ws.close(), message, sent, requests, streams};
}

test('fast socket failures cannot postpone HTTP polling or churn a pending stream', async () => {
  const p = page();
  for (let i = 0; i < 10; i++) { p.close(); await p.advance(1000); }
  assert.equal(p.requests.length, 6);
  assert.ok(p.requests.every(r => r.url === '/api/status' && r.options.headers.Authorization));
  assert.equal(p.streams.length, 1);
  p.open();
  await p.advance(5000);
  assert.equal(p.requests.length, 6);
});

test('video recovers with a live socket, backs off and drops old retries on re-pair', async () => {
  const p = page();
  p.open();
  const screen = p.ids.screen;
  screen.onerror();
  assert.ok(screen.hidden && p.ids.handle.hidden && p.ids['cam-bar'].hidden);
  await p.advance(350);
  assert.equal(p.streams.length, 2);
  screen.onerror();
  await p.advance(699);
  assert.equal(p.streams.length, 2);
  await p.advance(1);
  assert.equal(p.streams.length, 3);
  screen.onload();
  assert.ok(!screen.hidden && !p.ids.handle.hidden);
  const oldError = screen.onerror;
  screen.onerror();
  p.ids['btn-setup'].click();
  p.ids['in-token'].value = 'replacement';
  p.ids['in-pin'].value = '1234';
  await p.ids['setup-form'].submit({preventDefault() {}});
  oldError();
  await p.advance(1000);
  assert.equal(p.streams.length, 4);
  assert.match(p.streams.at(-1), /replacement/);
});

const first = {pointerId:1, clientX:90, clientY:180};
const second = {pointerId:2, clientX:300, clientY:550};
test('cancelling an edge contact sends neither Back nor a tap', () => {
  const p = page(); p.open();
  const s = p.ids.screen;
  for (const x of [8, 80]) {
    s.pointerdown({...first, clientX:8});
    s.pointermove({...first, clientX:x});
    s.pointercancel(first);
    s.pointerup(first);
  }
  assert.deepEqual(p.sent, []);
});

for (const contact of [first, second]) {
  test('cancel contact ' + contact.pointerId + ' releases the original finger only', async () => {
    const p = page(); p.open();
    const s = p.ids.screen;
    s.pointerdown(first);
    s.pointermove({...first, clientX:180});
    s.pointerdown(second);
    s.pointercancel(contact);
    s.pointerup(contact === first ? second : first);
    await p.advance(30);
    assert.deepEqual(p.sent, [{t:'touch',x:.25,y:.25,down:1},{t:'touch',x:.5,y:.25,down:0,cancel:1}]);
    s.pointerdown(first);
    s.pointerdown(second);
    s.pointerup(contact);
    s.pointerup(contact === first ? second : first);
    assert.deepEqual(p.sent.filter(c => c.btn), [{t:'input',btn:'B'}]);
  });
}

test('a rejected command is visible and is never retried', async () => {
  const p = page(); p.open();
  p.message({t:'error', command:'input', error:'unfocused'});
  assert.match(p.ids.notice.textContent, /focus/);
  await p.advance(3100);
  assert.ok(p.ids.notice.hidden);
  assert.equal(p.sent.length + p.requests.length, 0);
});

test('a socket opening mid-drag cannot steal the HTTP cancellation', async () => {
  const p = page();
  p.ids.screen.pointerdown(first);
  p.open();
  p.ids.screen.pointercancel(first);
  assert.equal(p.sent.length, 0);
  await new Promise(setImmediate);
  assert.equal(p.requests.length, 2);
  assert.match(p.requests[1].url, /down=0&cancel=1/);
});


test('slow HTTP press finishes before cancellation, without a backlog of moves', async () => {
  let finish;
  const pending = new Promise(resolve => { finish = resolve; });
  const p = page(() => pending);
  const screen = p.ids.screen;
  screen.pointerdown(first);
  for (const x of [100, 120, 180]) {
    screen.pointermove({...first, clientX:x});
    await p.advance(20);
  }
  screen.pointercancel(first);
  assert.equal(p.requests.length, 1);
  assert.match(p.requests[0].url, /down=1/);
  finish();
  await new Promise(setImmediate);
  assert.equal(p.requests.length, 2);
  assert.match(p.requests[1].url, /x=0.5000&y=0.2500&down=0&cancel=1/);
});

test('socket loss never transfers a held pointer to HTTP', () => {
  const p = page(); p.open();
  p.ids.screen.pointerdown(first);
  p.close();
  p.ids.screen.pointerup(first);
  assert.equal(p.sent.length, 1);
  assert.equal(p.requests.length, 0);
});

function mobileSetup(hash, ok) {
  const setup = readFileSync(__dirname + '/../pengvin/ifruit-companion/native/assets/setup.html', 'utf8');
  const fields = {'#actions': {hidden: true}}, requests = [], storage = new Map();
  const location = {hash, host: '192.168.1.5:8768', origin: 'http://192.168.1.5:8768',
    replace(url) { this.next = url; }};
  vm.runInNewContext(setup.split('<script>')[1].split('</script>')[0], {
    document: {querySelector: id => fields[id] ??= {}}, location,
    localStorage: {setItem: (key, value) => storage.set(key, value)},
    fetch: async (url, options) => {
      requests.push([url, options.method, options.headers.Authorization]);
      return {ok, json: async () => ({token: 'test-token', pin: '0123'})};
    }
  });
  return {fields, requests, storage, location};
}

test('one scan offers the app link without consuming the code, or pairs this browser', async () => {
  const code = 'a1'.repeat(16);
  const {fields, requests, storage, location} = mobileSetup('#' + code, true);
  assert.equal(fields['#actions'].hidden, false);
  assert.equal(fields['#open'].href, 'ifruit://pair?host=' + encodeURIComponent(location.origin) + '&code=' + code);
  assert.deepEqual(requests, []);
  assert.equal(storage.size, 0);
  await fields['#web'].onclick();
  assert.deepEqual(requests, [['/pair', 'POST', 'Pair ' + code]]);
  assert.equal(storage.get('ifruit_t'), 'test-token');
  assert.equal(storage.get('ifruit_pin'), '0123');
  assert.equal(location.next, '/');
});

test('invalid and expired QR links cannot overwrite a previous web pairing', async () => {
  for (const hash of ['', '#123', '#' + 'a'.repeat(32) + '&pin=1234']) {
    const {fields, requests} = mobileSetup(hash, true);
    assert.equal(fields['#actions'].hidden, true);
    assert.deepEqual(requests, []);
  }
  const {fields, storage, location} = mobileSetup('#' + '0'.repeat(32), false);
  storage.set('ifruit_t', 'previous');
  await fields['#web'].onclick();
  assert.equal(storage.get('ifruit_t'), 'previous');
  assert.match(fields['#message'].textContent, /new QR/);
  assert.equal(location.next, undefined);
});

test('browser menu navigates VISE without direct touch', () => {
  const p = page();
  p.open();
  p.message({t:'status', phone_visible:true, touch:false});
  const sequence = ['LEFT', 'UP', 'DOWN', 'RIGHT', 'A', 'B'];
  p.ids.handle.click();
  for (const btn of sequence) {
    if (btn === 'B') p.ids.handle.click();
    assert.equal(p.ids['sheet-bg'].hidden, false);
    p.buttons[btn].click();
    assert.equal(p.ids['sheet-bg'].hidden, btn === 'A' || btn === 'B');
  }
  assert.deepEqual(p.sent, sequence.map(btn => ({t:'input', btn})));
});

test('view-only apps keep video and settings but never forward controls', async () => {
  const p = page(); p.open();
  const s = p.ids.screen;
  p.message({t:'status', phone_visible:true, view_only:true});
  assert.ok(!s.hidden && !p.ids['view-only'].hidden);
  assert.ok(p.buttons.A.disabled && p.ids['btn-stow'].disabled);
  p.ids.handle.click();
  p.ids['btn-fps'].click();
  assert.deepEqual(p.sent, [{t:'config', fps:30}]);
  p.sent.length = 0;
  for (const socket of [true, false]) {
    if (!socket) p.close();
    s.pointerdown(first);
    s.pointermove(second);
    s.pointerup(first);
    s.wheel({deltaY:1});
    p.buttons.DOWN.click();
    p.ids['btn-stow'].click();
    await p.advance(30);
  }
  assert.deepEqual(p.sent, []);
  assert.deepEqual(p.requests, []);
});

test('switching to view-only discards gestures without replaying them on return', async () => {
  const p = page(); p.open();
  const s = p.ids.screen;
  s.pointerdown(first);
  s.pointermove({...first, clientX:160});
  p.message({t:'status', phone_visible:true, view_only:true});
  s.pointerup(first);
  s.pointerdown(second);
  p.message({t:'status', phone_visible:true});
  s.pointerup(second);
  await p.advance(20);
  assert.deepEqual(p.sent, [{t:'touch', x:.25, y:.25, down:1}]);
  assert.ok(p.ids['view-only'].hidden && !p.buttons.A.disabled && !p.ids['btn-stow'].disabled);
  p.buttons.A.click();
  assert.deepEqual(p.sent.at(-1), {t:'input', btn:'A'});
});

const menu = {t:'status', phone_visible:true, menu_touch:true, touch:true, view_only:false};
const normal = {t:'status', phone_visible:true, touch:true};
test('touch menus keep navigation, settings, taps and scrolling while blocking X, Y and Stow', () => {
  const p = page(); p.open();
  // A stale camera bit must not consume menu gestures or hide the controls.
  p.message({...menu, camera:true});
  assert.ok(!p.ids.handle.hidden && p.ids['cam-bar'].hidden && p.ids['view-only'].hidden);
  p.ids.handle.click();
  for (const b of [p.buttons.X, p.buttons.Y, p.ids['btn-stow']]) {
    assert.equal(b.disabled, true);
    b.click();
    assert.equal(p.ids['sheet-bg'].hidden, false);
  }
  p.ids['btn-fps'].click();
  const allowed = ['LEFT','UP','DOWN','RIGHT','LB','RB','B','A'];
  for (const btn of allowed) {
    p.ids.handle.click();
    assert.equal(p.buttons[btn].disabled, false);
    p.buttons[btn].click();
  }
  const s = p.ids.screen;
  s.pointerdown(first);
  p.message(menu);
  s.pointerup(first);
  s.wheel({deltaY:1});
  assert.deepEqual(p.sent, [
    {t:'config', fps:30}, ...allowed.map(btn => ({t:'input',btn})),
    {t:'touch',x:.25,y:.25,down:1}, {t:'touch',x:.25,y:.25,down:0}, {t:'touch',wheel:-1}
  ]);
  p.message(normal);
  for (const b of [p.buttons.X, p.buttons.Y, p.ids['btn-stow']]) {
    assert.equal(b.disabled, false);
    b.click();
  }
  assert.deepEqual(p.sent.slice(-3), [{t:'input',btn:'X'}, {t:'input',btn:'Y'}, {t:'lock'}]);
});

test('menu changes discard pending touch, edge and two-finger gestures in both directions', async () => {
  const p = page(); p.open();
  const s = p.ids.screen;
  for (const [from,to] of [[normal,menu], [menu,normal], [menu,{...normal,view_only:true}]]) {
    p.message(from);
    p.sent.length = 0;
    s.pointerdown(first);
    s.pointermove({...first, clientX:160});
    p.message(to);
    s.pointerup(first);
    await p.advance(20);
    assert.deepEqual(p.sent, [{t:'touch', x:.25, y:.25, down:1}]);
    p.message(from);
    s.pointerdown({...first,clientX:8});
    p.message(to);
    s.pointerup(first);
    assert.equal(p.sent.length, 1);
    p.message(from);
    s.pointerdown(first);
    s.pointerdown(second);
    p.sent.length = 0;
    p.message(to);
    s.pointerup(first);
    s.pointerup(second);
    assert.deepEqual(p.sent, []);
  }
});

test('menu controls also constrain HTTP fallback and drop queued releases on exit', async () => {
  let finish;
  const pending = new Promise(resolve => { finish = resolve; });
  const p = page(() => pending); p.open();
  const s = p.ids.screen;
  p.message(menu);
  p.close();
  p.buttons.X.click();
  p.buttons.Y.click();
  p.ids['btn-stow'].click();
  p.buttons.LB.click();
  s.pointerdown(first);
  s.pointerup(first);
  s.pointerdown(second);
  s.pointerup(second);
  p.open();
  finish();
  await new Promise(setImmediate);
  assert.equal(p.requests.length, 2);
  assert.match(p.requests[0].url, /btn=LB/);
  assert.match(p.requests[1].url, /down=1/);
  assert.deepEqual(p.sent, []);
});

for (const [app,status] of [['view-only',{...normal,view_only:true}], ['touch menu',menu]]) {
  test('a delayed HTTP press cannot replay queued moves across a ' + app + ' app', async () => {
    let finish;
    const pending = new Promise(resolve => { finish = resolve; });
    const p = page(() => pending);
    const s = p.ids.screen;
    s.pointerdown(first);
    s.pointermove({...first, clientX:160});
    await p.advance(20);
    p.open();
    p.message(status);
    p.message(normal);
    s.pointerup(first);
    finish();
    await new Promise(setImmediate);
    assert.equal(p.requests.length, 1);
    assert.match(p.requests[0].url, /down=1/);
    assert.deepEqual(p.sent, []);
    s.pointerdown(first);
    s.pointerup(first);
    assert.deepEqual(p.sent.map(m => m.down), [1, 0]);
  });
}
