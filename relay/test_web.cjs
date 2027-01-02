// Execute the shipped web client with controlled time and synthetic DOM events.
// All WebSocket and HTTP traffic stays in this test process.
const assert = require('node:assert/strict');
const {test} = require('node:test');
const {readFileSync} = require('node:fs');
const vm = require('node:vm');
const html = readFileSync(__dirname + '/ifruit-relay.py', 'utf8');
const source = html.split('<script>')[1].split('</script>')[0];

function page(onRequest, browser = {}) {
  const storage = new Map([['ifruit_t','fixture'],['ifruit_pin','fixture']]);
  const ids = {}, timers = new Map(), sent = [], requests = [], streams = [];
  let ws, now = 0, seq = 0;
  function element() {
    const classes = new Set();
    return {
      click() { this.onclick?.(); },
      classList: {
        add: name => classes.add(name), remove: name => classes.delete(name),
        contains: name => classes.has(name),
        toggle: (name, yes) => yes ? classes.add(name) : classes.delete(name)
      },
      get hidden() { return classes.has('hidden'); },
      set src(value) { streams.push(value); },
      addEventListener(type, fn) { this[type] = fn; },
      setPointerCapture() {},
      replaceChildren(...nodes) { this.children = nodes; },
      setAttribute(name,value) { this[name] = value; },
      removeAttribute(name) { if (name === "src") streams.push(null); else delete this[name]; },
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
  const buttons = {}, cameras = {}, window = element();
  window.confirm = () => true;
  for (const [, btn] of html.matchAll(/<button data-btn="([A-Z]+)">/g)) {
    buttons[btn] = {...element(), dataset:{btn}};
  }
  for (const [, cam] of html.matchAll(/data-cam="([a-z_]+)"/g)) {
    cameras[cam] = {...element(), dataset:{cam}};
  }
  const document = {...element(), createElement:browser.gpsDom ? element : undefined, hidden:false, getElementById:id => ids[id] ??= element(),
      querySelectorAll:selector => selector === '[data-btn]' ? Object.values(buttons)
        : selector === '[data-cam]' ? Object.values(cameras) : []};
  vm.runInNewContext(source, {
    document, window, location:{hash:'', protocol:'http:', host:'localhost'},
    localStorage:{getItem:key => storage.get(key) ?? 'fixture', setItem:(key,value) => storage.set(key,value)},
    WebSocket:class {
      constructor() { ws = this; }
      close() { this.readyState = 3; this.onclose?.(); }
      send(message) { sent.push(JSON.parse(message)); }
    },
    fetch:async (url, options) => {
      requests.push({url, options});
      const response = onRequest && await onRequest(url);
      if (response) return response;
      return {ok:true, json:async () => ({phone_visible:true})};
    },
    ...browser, AbortController, AbortSignal, performance:{now:() => now}, setTimeout:schedule,
    clearTimeout:id => timers.delete(id), requestAnimationFrame:cb => schedule(cb, 16)
  });
  function message(value) { ws.onmessage({data:JSON.stringify(value)}); }
  function open() {
    ws.readyState = 1;
    ws.onopen();
    message({t:'status', phone_visible:true});
    ids.screen.onload();
  }
  function hide(hidden) { document.hidden = hidden; document.visibilitychange(); }
  return {ids, storage, buttons, cameras, window, hide, socket:()=>ws, stall:ms=>{now+=ms;}, advance, open, close:() => ws.close(), message, sent, requests, streams};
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
  assert.equal(p.streams.filter(Boolean).length, 2);
  screen.onerror();
  await p.advance(699);
  assert.equal(p.streams.filter(Boolean).length, 2);
  await p.advance(1);
  assert.equal(p.streams.filter(Boolean).length, 3);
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
  assert.equal(p.streams.filter(Boolean).length, 4);
  assert.match(p.streams.at(-1), /replacement/);
});

const first = {pointerId:1, clientX:90, clientY:180};
const second = {pointerId:2, clientX:300, clientY:550};
const interrupted = [
  {t:'touch', x:.25, y:.25, down:1},
  {t:'touch', x:160/360, y:.25, down:0, cancel:1}
];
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
  const window = {}, fields = {'#actions': {hidden: true}}, requests = [], storage = new Map();
  const location = {hash, host: '192.168.1.5:8768', origin: 'http://192.168.1.5:8768',
    replace(url) { this.next = url; }};
  vm.runInNewContext(setup.split('<script>')[1].split('</script>')[0], {
    document: {querySelector: id => fields[id] ??= {}}, location, window,
    localStorage: {setItem: (key, value) => storage.set(key, value)},
    fetch: async (url, options) => {
      requests.push([url, options.method, options.headers.Authorization]);
      return {ok, json: async () => ({token: 'test-token', pin: '0123',deviceID:'ab1234'+'cd'.repeat(9)})};
    }
  });
  return {fields, requests, storage, location, window};
}

test('reusing an install tab updates the browser offer and ignores an obsolete response', async () => {
  const {fields, requests, storage, location, window} = mobileSetup('', true);
  assert.equal(fields['#actions'].hidden,true);
  location.hash = '#' + 'a'.repeat(32);
  window.onhashchange();
  assert.equal(fields['#actions'].hidden,false);
  const pending = fields['#web'].onclick();
  location.hash = '';
  window.onhashchange();
  await pending;
  assert.equal(fields['#actions'].hidden,true);
  assert.equal(fields['#open'].href,'');
  assert.equal(fields['#web'].onclick,null);
  assert.equal(requests.length,1);
  assert.equal(storage.size,0);
  assert.equal(location.next,undefined);
});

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

test('opening a native phone shows temporary feedback and discards early taps', () => {
  const p = page(); p.open();
  const wait = p.ids['view-only'];
  p.message({t:'status', phone_visible:true, native_waiting:true, view_only:true});
  assert.ok(!wait.hidden && wait.textContent.includes('Waiting for phone controls'));
  p.ids.screen.pointerdown(first);
  p.message({t:'status', phone_visible:true, touch:true});
  assert.ok(wait.hidden);
  p.ids.screen.pointerup(first);
  assert.deepEqual(p.sent, []);
  p.message({t:'status', phone_visible:true, view_only:true});
  assert.ok(!wait.hidden && wait.textContent.includes('Use in-game controls'));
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
  assert.deepEqual(p.sent, interrupted);
  assert.ok(p.ids['view-only'].hidden && !p.buttons.A.disabled && !p.ids['btn-stow'].disabled);
  p.buttons.A.click();
  assert.deepEqual(p.sent.at(-1), {t:'input', btn:'A'});
});

const menu = {t:'status', phone_visible:true, menu_touch:true, touch:true, view_only:false};
const normal = {t:'status', phone_visible:true, touch:true};
const managed = {t:'status', phone_visible:true, managed_app:true, touch:false};
const scoped = (base, route_id) => ({...base, scoped_input:true, route_id});
const startup = {...scoped(menu,81), back_only:true};

for (const socket of [true, false]) {
  const transport = socket ? 'WebSocket' : 'HTTP';
  const values = p => socket ? p.sent : p.requests.map(({url}) => {
    const [path, query] = url.split('?');
    return {t:path.slice(5), ...Object.fromEntries(new URLSearchParams(query))};
  });
  test(transport + ' camera controls follow the viewfinder and gyro resets on focus loss', async () => {
    const p = page(); p.open();
    if (!socket) p.close();
    const s = p.ids.screen;
    p.cameras.take.click();
    p.message(scoped({...normal, camera:true}, 82));
    p.cameras.zoom_in.click();
    s.pointerdown(first);
    s.pointermove({...first, clientX:160});
    await p.advance(20);
    assert.deepEqual(values(p).map(a => [a.t, Number(a.route_id)]), [['camera',82],['look',82]]);
    s.pointermove({...first, clientX:221});
    p.cameras.exit.pointerdown();
    p.message(scoped({...normal, camera:true}, 83));
    p.cameras.exit.click();
    await p.advance(25);
    assert.equal(values(p).length, 2);
    p.ids['btn-gyro'].click();
    p.window.blur();
    p.window.deviceorientation({alpha:80, beta:60});
    p.window.deviceorientation({alpha:84, beta:61});
    p.window.focus();
    p.window.deviceorientation({alpha:89, beta:61});
    await p.advance(20);
    assert.equal(values(p).length, 2);
    p.window.deviceorientation({alpha:92, beta:61});
    await p.advance(20);
    assert.deepEqual(values(p).slice(2).map(a => [a.t, Number(a.route_id)]), [['look',83]]);
    p.message({...normal, camera:true});
    p.cameras.exit.click();
    assert.equal(values(p).at(-1).action, 'exit');
    assert.equal(values(p).at(-1).route_id, undefined);
  });
  test(transport + ' startup accepts scoped Back only, including edge and two-finger Back', async () => {
    const p = page(); p.open();
    if (!socket) p.close();
    const s = p.ids.screen;
    p.message({...startup, camera:true, tap_select:true});
    p.ids.handle.click();
    assert.ok(p.ids['cam-bar'].hidden && p.ids['managed-hint'].hidden && !p.ids['back-hint'].hidden);
    const blocked = [...Object.values(p.buttons).filter(b => b !== p.buttons.B), p.ids['btn-stow']];
    for (const b of blocked) {
      assert.ok(b.disabled && b.classList.contains('hidden'));
      b.click();
    }
    assert.ok(!p.buttons.B.disabled && !p.buttons.B.classList.contains('hidden'));
    s.wheel({deltaY:1});
    s.pointerdown(first);
    s.pointerup(first);
    s.pointerdown(first);
    s.pointermove({...first, clientY:360});
    await p.advance(20);
    s.pointerup({...first, clientY:360});
    s.pointerdown({...first, timeStamp:0});
    s.pointerup({...first, timeStamp:900});
    const edge = {...first, clientX:7};
    s.pointerdown(edge);
    s.pointerup(edge);
    s.pointerdown(edge);
    s.pointermove({...edge, clientY:300});
    s.pointerup(first);
    assert.deepEqual(values(p), []);
    p.buttons.B.click();
    s.pointerdown(edge);
    s.pointerup(first);
    s.pointerdown(first);
    s.pointerdown(second);
    s.pointerup(second);
    s.pointerup(first);
    assert.deepEqual(values(p).map(a => [a.t,a.btn,Number(a.route_id)]), Array(3).fill(['input','B',81]));
    p.ids['btn-fps'].click();
    assert.equal(values(p).at(-1).t, 'config');
    p.message(normal);
    assert.ok(p.ids['back-hint'].hidden && blocked.every(b => !b.disabled && !b.classList.contains('hidden')));
  });
  test(transport + ' startup handoff cancels the old press and drops delayed Back even on reused routes', async () => {
    const p = page(); p.open();
    if (!socket) p.close();
    const s = p.ids.screen;
    p.message(scoped(menu,81));
    p.buttons.B.pointerdown(first);
    s.pointerdown(first);
    s.pointermove({...first,clientX:160});
    p.message(startup);
    p.buttons.B.click();
    s.pointerup(first);
    await p.advance(20);
    await new Promise(setImmediate);
    p.buttons.B.keydown({key:'Enter'});
    s.pointerdown(first);
    s.pointerdown(second);
    p.message(scoped(menu,81));
    p.buttons.B.click();
    s.pointerup(second);
    s.pointerup(first);
    assert.deepEqual(values(p).map(a => [Number(a.route_id), a.cancel ? 'cancel' : Number(a.down)]),
      [[81,1],[81,'cancel']]);
    p.buttons.A.click();
    assert.equal(values(p).at(-1).btn, 'A');
  });
  test(transport + ' scopes native keys, menu gestures, wheels, holds and cancellations', async () => {
    const p = page(); p.open();
    if (!socket) p.close();
    const s = p.ids.screen;
    for (const status of [scoped(normal,37), scoped(menu,4294967295)]) {
      p.message(status);
      p.buttons.B.click();
      s.wheel({deltaY:-1});
      s.pointerdown(first);
      s.pointermove({...first,clientY:230});
      await p.advance(20);
      await new Promise(setImmediate); // Let HTTP send this move before cancellation.
      s.pointercancel(first);
      s.pointerdown({...first,timeStamp:120});
      p.message(status);
      s.pointerup({...first,timeStamp:940});
      await new Promise(setImmediate);
      const sent = values(p).slice(-7);
      assert.deepEqual(sent.map(a => a.btn ?? (a.wheel ? 'wheel' : a.cancel ? 'cancel' : String(a.down))),
        ['B','wheel','1','1','cancel','1','0']);
      assert.ok(sent.every(a => Number(a.route_id) === status.route_id));
      assert.equal(sent.at(-1).held_ms?.toString(), status.menu_touch ? '820' : undefined);
    }
    p.ids['btn-fps'].click();
    assert.equal(values(p).at(-1).route_id, undefined);
  });
  test(transport + ' same-mode handover discards held buttons, movement, edge Back and old lifts', async () => {
    const p = page(); p.open();
    if (!socket) p.close();
    const s = p.ids.screen;
    p.message(scoped(menu,11));
    p.buttons.A.pointerdown(first);
    s.pointerdown(first);
    s.pointermove({...first,clientY:230});
    p.message(scoped(menu,12));
    s.pointerup(first);
    p.buttons.A.click();
    s.pointerdown({...first,clientX:6});
    p.message(scoped(menu,13));
    s.pointerup(first);
    await p.advance(20);
    await new Promise(setImmediate);
    s.pointerdown(first);
    s.pointerup(first);
    await new Promise(setImmediate);
    assert.deepEqual(values(p).map(a => [Number(a.route_id), a.cancel ? 'cancel' : Number(a.down)]),
      [[11,1],[11,'cancel'],[13,1],[13,0]]);
  });
}

test('delayed HTTP cancellation retains its original route across multiple handovers', async () => {
  let finish;
  const pending = new Promise(resolve => { finish = resolve; });
  const p = page(() => pending);
  const s = p.ids.screen;
  p.message(scoped(normal,41));
  s.pointerdown(first);
  s.pointermove({...first,clientY:220});
  await p.advance(20);
  s.pointerup(first);
  p.message(scoped(menu,42));
  s.pointerdown(second);
  p.message(scoped(menu,43));
  s.pointerup(second);
  finish();
  await new Promise(setImmediate);
  assert.deepEqual(p.requests.map(r => r.url), [
    '/api/touch?x=0.2500&y=0.2500&down=1&route_id=41',
    '/api/touch?x=0&y=0&down=0&cancel=1&route_id=41'
  ]);
});

test('directional VISE menus explain tap selection while keeping the menu touch transport', () => {
  const p = page(); p.open();
  p.message({...scoped(menu,45),tap_select:true});
  assert.ok(!p.ids['managed-hint'].hidden && p.buttons.LB.disabled && p.buttons.RB.disabled);
  const s = p.ids.screen;
  s.pointerdown(first);
  s.pointerup(first);
  assert.deepEqual(p.sent.map(a => [a.t,a.down,a.route_id]), [['touch',1,45],['touch',0,45]]);
  p.message(scoped(menu,46));
  assert.ok(p.ids['managed-hint'].hidden && !p.buttons.LB.disabled && !p.buttons.RB.disabled);
});

test('invalid advertised routes never downgrade to an unscoped tap or button', () => {
  const p = page(); p.open();
  for (const id of [undefined,0,-1,'12',1.5,0x100000000]) {
    p.message(scoped(normal,id));
    p.ids.screen.pointerdown(first);
    p.ids.screen.pointerup(first);
    p.ids.screen.wheel({deltaY:1});
    p.buttons.A.click();
  }
  assert.deepEqual([...p.sent,...p.requests], []);
});

test('incomplete startup status cannot send an unscoped or native Back', () => {
  const p = page(); p.open();
  for (const status of [{...menu,back_only:true}, {...startup, route_id:0},
                        {...startup, menu_touch:false}, {...startup, view_only:true}]) {
    p.message(status);
    p.buttons.B.click();
    p.ids.screen.pointerdown({...first, clientX:6});
    p.ids.screen.pointerup(first);
  }
  assert.deepEqual([...p.sent,...p.requests], []);
});

for (const socket of [true, false]) {
  const transport = socket ? 'WebSocket' : 'HTTP';
  test(transport + ' sends local menu hold time only on the stationary lift', async () => {
    const p = page(); p.open(); p.message(menu);
    if (!socket) p.close();
    const s = p.ids.screen;
    for (const ms of [799, 800, 930.75, 30001]) {
      s.pointerdown({...first, timeStamp:10});
      s.pointerup({...first, timeStamp:10 + ms});
    }
    await new Promise(setImmediate);
    if (socket) {
      assert.deepEqual(p.sent.map(x => x.down), [1,0,1,0,1,0,1,0]);
      assert.deepEqual(p.sent.map(x => x.held_ms),
        [undefined,undefined,undefined,800,undefined,930,undefined,undefined]);
    } else {
      assert.deepEqual(p.requests.map(r => r.url), ['', '', '', '&held_ms=800', '', '&held_ms=930', '', '']
        .map((suffix,i) => '/api/touch?x=0.2500&y=0.2500&down=' + (1-i%2) + suffix));
    }
  });
  test(transport + ' never reports holds after travel, cancel, handoff or another action', async () => {
    for (const reason of ['motion', 'coalesced', 'lift', 'cancel', 'second', 'handoff', 'button', 'wheel', 'native']) {
      const p = page(); p.open(); p.message(reason === 'native' ? normal : menu);
      if (!socket) p.close();
      const s = p.ids.screen;
      s.pointerdown({...first, timeStamp:50});
      const moved = {...first, clientY:208};
      if (reason === 'motion') { s.pointermove(moved); s.pointermove(first); }
      if (reason === 'coalesced') s.pointermove({...first, getCoalescedEvents:() => [moved]});
      if (reason === 'cancel') s.pointercancel(first);
      if (reason === 'second') s.pointerdown({...second,timeStamp:920});
      if (reason === 'handoff') { p.message(normal); p.message(menu); }
      if (reason === 'button') p.buttons.A.click();
      if (reason === 'wheel') s.wheel({deltaY:1});
      s.pointerup({...(reason === 'lift' ? moved : first), timeStamp:1020});
      await new Promise(setImmediate);
      assert.ok(p.sent.every(x => !('held_ms' in x)), reason);
      assert.ok(p.requests.every(r => !r.url.includes('held_ms')), reason);
    }
  });
}

for (const socket of [true, false]) {
  test('managed ' + (socket ? 'WebSocket' : 'HTTP') + ' inputs belong to the app that received the press', () => {
    const p = page(); p.open();
    if (!socket) p.close();
    const s = p.ids.screen;
    let route = 10;
    const change = () => p.message({...managed, route_id:++route});
    change();
    s.pointerdown(first);
    change();
    s.pointerup(first);
    s.pointerdown(first);
    s.pointerdown(second);
    change();
    s.pointerup(second);
    s.pointerup(first);
    p.buttons.B.pointerdown(first);
    p.buttons.A.keydown({key:' '});
    change();
    p.buttons.B.click();
    p.buttons.A.click();
    assert.deepEqual([...p.sent, ...p.requests], []);

    const route_id = 0xffffffff;
    p.message({...managed, route_id});
    s.pointerdown(first);
    p.message({...managed, route_id}); // Same owner on the next status tick.
    s.pointerup(first);
    s.pointerdown(first);
    s.pointerup({...first,clientY:120});
    s.wheel({deltaY:1});
    s.pointerdown(first);
    s.pointerdown(second);
    s.pointerup(first);
    s.pointerup(second);
    for (const btn of ['LEFT', 'RIGHT', 'B', 'A']) {
      p.buttons[btn].pointerdown(first);
      p.buttons[btn].click();
    }
    const keys = ['A', 'UP', 'DOWN', 'B', 'LEFT', 'RIGHT', 'B', 'A'];
    assert.deepEqual(p.sent, socket ? keys.map(btn => ({t:'input', btn, route_id})) : []);
    assert.deepEqual(p.requests.map(r => r.url),
      socket ? [] : keys.map(btn => `/api/input?btn=${btn}&ms=55&route_id=${route_id}`));
  });
}

test('old managed and ordinary clients keep the unscoped input protocol', () => {
  const p = page(); p.open();
  for (const status of [managed, {...managed, route_id:0}, {...normal, route_id:42}]) {
    p.message(status);
    p.buttons.A.click();
  }
  assert.deepEqual(p.sent, Array(3).fill({t:'input', btn:'A'}));
});

test('a malformed app route never becomes an unscoped command', () => {
  const p = page(); p.open();
  for (const route_id of [-1, 1.1, '9', 0x100000000]) {
    p.message({...managed, route_id});
    p.buttons.A.click();
    p.ids.screen.pointerdown(first);
    p.ids.screen.pointerup(first);
  }
  assert.deepEqual([...p.sent, ...p.requests], []);
});

test('a stale managed HTTP key is reported without sending it again to the next app', async () => {
  let finish;
  const p = page(() => new Promise(resolve => { finish = resolve; }));
  p.open(); p.close();
  p.message({...managed, route_id:23});
  p.buttons.UP.click();
  p.message(normal);
  finish({status:409, json:async () => ({error:'stale_route'})});
  await new Promise(setImmediate);
  assert.match(p.ids.notice.textContent, /app changed/i);
  assert.deepEqual(p.requests.map(r => r.url), ['/api/input?btn=UP&ms=55&route_id=23']);
});

test('managed controls offer only directions, Back and Select while settings stay available', () => {
  const p = page(); p.open();
  p.message({...managed, camera:true});
  assert.ok(!p.ids.handle.hidden && p.ids['cam-bar'].hidden && !p.ids['managed-hint'].hidden);
  p.ids.handle.click();
  const blocked = [p.buttons.X, p.buttons.Y, p.buttons.LB, p.buttons.RB, p.ids['btn-stow']];
  for (const b of blocked) {
    assert.ok(b.disabled);
    assert.ok(b.classList.contains('hidden'));
    b.click();
    assert.equal(p.ids['sheet-bg'].hidden, false);
  }
  p.ids['btn-fps'].click();
  const allowed = ['LEFT', 'RIGHT', 'UP', 'DOWN', 'A', 'B'];
  for (const btn of allowed) {
    assert.equal(p.buttons[btn].disabled, false);
    p.buttons[btn].click();
  }
  assert.deepEqual(p.sent, [{t:'config', fps:30}, ...allowed.map(btn => ({t:'input',btn}))]);
  p.message(normal);
  assert.ok(p.ids['managed-hint'].hidden);
  for (const b of blocked) assert.ok(!b.disabled && !b.classList.contains('hidden'));
});

test('registered app gestures send a single button and never a raw pointer', async () => {
  const p = page(); p.open(); p.message(managed);
  const s = p.ids.screen;
  for (const [dx, dy] of [[0,0], [24,0], [-28,0], [0,25], [0,-27]]) {
    s.pointerdown(first);
    s.pointermove({...first, clientX:first.clientX + dx/2, clientY:first.clientY + dy/2});
    await p.advance(20);
    p.message(managed); // repaint while touching
    s.pointerup({...first, clientX:first.clientX + dx, clientY:first.clientY + dy});
  }
  s.pointerdown({...first, clientX:8});
  s.pointerup(first);
  s.wheel({deltaY:1});
  s.wheel({deltaY:-1});
  assert.deepEqual(p.sent, ['A','RIGHT','LEFT','DOWN','UP','B','DOWN','UP'].map(btn => ({t:'input',btn})));
  assert.deepEqual(p.requests, []);
});

test('managed HTTP mode rejects holds, cancelled taps, global controls and old gestures', async () => {
  const p = page(); p.open(); p.message(managed); p.close();
  const s = p.ids.screen;
  s.pointerdown(first);
  await p.advance(500);
  s.pointerup(first);
  for (const reason of ['lostpointercapture','pointercancel']) {
    s.pointerdown(first);
    s[reason](first);
    s.pointerup(first);
  }
  for (const b of [p.buttons.X, p.buttons.Y, p.buttons.LB, p.buttons.RB, p.ids['btn-stow']]) b.click();
  s.pointerdown(first);
  p.message(normal);
  s.pointerup(first);
  p.message(managed);
  assert.deepEqual(p.requests, []);
  s.pointerdown(first);
  s.pointerup(first);
  s.pointerdown(first);
  s.pointerup({...first, clientY:210});
  assert.deepEqual(p.requests.map(r => r.url), ['/api/input?btn=A&ms=55','/api/input?btn=DOWN&ms=55']);
  assert.deepEqual(p.sent, []);
});

for (const status of [normal,menu,managed]) {
  const name = status.managed_app ? 'managed' : status.menu_touch ? 'menu' : 'native';
  test(name + ' two-finger Back requires a quick stationary pair, in either lift order', async () => {
    const p = page(); p.open(); p.message(status);
    const s = p.ids.screen;
    for (const invalid of ['drag', 'late', 'hold', 'first moved', 'second moved', 'third']) {
      s.pointerdown(first);
      if (invalid === 'drag') {
        s.pointermove({...first, clientX:130});
        s.pointermove(first);
      }
      await p.advance(invalid === 'late' ? 200 : 60);
      s.pointerdown(second);
      if (invalid === 'third') {
        const third = {...second, pointerId:3};
        s.pointerdown(third);
        s.pointerup(third);
      }
      await p.advance(invalid === 'hold' ? 300 : 30);
      if (invalid === 'second moved') s.pointerup({...second, clientY:510});
      s.pointerup({...first, clientX:invalid === 'first moved' ? 128 : first.clientX});
      s.pointerup(second);
    }
    assert.deepEqual(p.sent.filter(c => c.btn), []);
    for (const lift of [first,second]) {
      s.pointerdown(first);
      await p.advance(20);
      s.pointerdown(second);
      await p.advance(60);
      s.pointerup(lift);
      s.pointerup(lift === first ? second : first);
    }
    assert.deepEqual(p.sent.filter(c => c.btn), [{t:'input',btn:'B'}, {t:'input',btn:'B'}]);
    const contacts = p.sent.filter(c => c.t === 'touch');
    assert.ok(contacts.every(c => c.down === 1 || c.cancel === 1));
    assert.equal(contacts.filter(c => c.cancel).length, status.managed_app ? 0 : 8);
  });
}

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
  for (const [from,to] of [[normal,menu], [menu,normal], [menu,{...normal,view_only:true}],
                           [normal,managed], [menu,managed]]) {
    p.message(from);
    p.sent.length = 0;
    s.pointerdown(first);
    s.pointermove({...first, clientX:160});
    p.message(to);
    s.pointerup(first);
    await p.advance(20);
    assert.deepEqual(p.sent, interrupted);
    p.message(from);
    s.pointerdown({...first,clientX:8});
    p.message(to);
    s.pointerup(first);
    assert.equal(p.sent.length, 2);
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
  assert.equal(p.requests.length, 3);
  assert.match(p.requests[0].url, /btn=LB/);
  assert.match(p.requests[1].url, /down=1/);
  assert.match(p.requests[2].url, /down=0&cancel=1/);
  assert.deepEqual(p.sent, []);
});

for (const [app,status] of [['view-only',{...normal,view_only:true}], ['touch menu',menu], ['managed',managed], ['startup',startup]]) {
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
    assert.equal(p.requests.length, 2);
    assert.match(p.requests[0].url, /down=1/);
    assert.match(p.requests[1].url, /down=0&cancel=1/);
    assert.deepEqual(p.sent, []);
    s.pointerdown(first);
    s.pointerup(first);
    assert.deepEqual(p.sent.map(m => m.down), [1, 0]);
  });
}

test('capture toast appears on photo, dispatches Save/Retake, and hides on camera exit', async () => {
  const p = page(); p.open();
  p.message({...normal, camera:true});
  assert.ok(p.ids['capture-toast'].hidden);
  p.cameras.take.click();
  assert.ok(!p.ids['capture-toast'].hidden);
  p.ids['toast-save'].click();
  assert.ok(p.ids['capture-toast'].hidden);
  assert.deepEqual(p.sent.slice(-2), [{t:'camera', action:'take'}, {t:'input', btn:'A'}]);
  p.cameras.take.click();
  p.ids['toast-retake'].click();
  assert.deepEqual(p.sent.at(-1), {t:'input', btn:'B'});
  p.cameras.take.click();
  await p.advance(5001);
  assert.ok(p.ids['capture-toast'].hidden);
  p.cameras.take.click();
  p.message({...normal, camera:false});
  assert.ok(p.ids['capture-toast'].hidden);
});

test('quick messages, live FPS/RTT stats, gallery auth, unpair, and pill nav', async () => {
  const p = page(async url => {
    if (url === '/api/gallery') return {ok:true, json:async () => ({photos:[{name:'GA8_12'}, {name:'../bad'}]})};
    if (url === '/api/unpair') return {ok:true,status:200,json:async () => ({ok:true,unpaired:true})};
    return null;
  });
  p.open();
  p.ids['standby-messages'].click({stopPropagation() {}});
  assert.deepEqual(p.sent.at(-1), {t:'quick_messages'});

  // Live FPS computed from frames delta over >=500ms
  p.message({t:'status', phone_visible:true, frames:100, stream_fps:60, jpeg_quality:62});
  await p.advance(1000);
  p.message({t:'status', phone_visible:true, frames:130, stream_fps:60, jpeg_quality:62});
  assert.match(p.ids.stats.textContent, /30 fps/);

  // Gallery fetches with Authorization header, never embeds token in URL
  await p.ids['btn-gallery'].click();
  const galReq = p.requests.find(r => r.url === '/api/gallery');
  assert.ok(galReq && galReq.options.headers.Authorization);
  assert.equal(p.ids['gallery-msg'].textContent, '1 photo');

  // Pill nav mode: tap = Back, swipe up >24px = sheet, long-press 400ms = Stow
  p.ids['btn-nav-style'].click();
  assert.equal(p.ids['btn-nav-style'].textContent, 'Pill');
  p.sent.length = 0;
  p.ids.handle.pointerdown({clientY:700});
  p.ids.handle.pointerup({clientY:695});
  assert.deepEqual(p.sent.at(-1), {t:'input', btn:'B'});
  p.ids.handle.pointerdown({clientY:700});
  p.ids.handle.pointermove({clientY:660});
  p.ids.handle.pointerup({clientY:660});
  assert.ok(!p.ids['sheet-bg'].hidden);
  p.ids['sheet-bg'].classList.add('hidden');
  p.ids.handle.pointerdown({clientY:700});
  await p.advance(420);
  p.ids.handle.pointerup({clientY:700});
  assert.deepEqual(p.sent.at(-1), {t:'lock'});

  // Unpair clears credentials and opens setup
  await p.ids['btn-unpair'].click();
  assert.ok(p.requests.some(r => r.url === '/api/unpair' && r.options.method === 'POST'));
  assert.ok(!p.ids.setup.hidden);
});

test('unpair needs an affirmative rotation reply and remains retryable', async () => {
  for (const bad of [
    () => { throw Error('offline'); },
    () => ({ok:false,status:503}),
    () => ({ok:true,status:202,json:async () => ({ok:true,unpaired:true})}),
    () => ({ok:true,status:200,json:async () => { throw Error('invalid JSON'); }}),
    ...[{ok:true},{ok:true,unpaired:false},{ok:'true',unpaired:true}].map(body =>
      () => ({ok:true,status:200,json:async () => body}))
  ]) {
    let attempt = 0;
    const p = page(url => {
      if (url === '/api/unpair') return ++attempt === 1 ? bad()
        : {ok:true,status:200,json:async () => ({ok:true,unpaired:true})};
    });
    p.open();
    await p.ids['btn-unpair'].click();
    assert.equal(p.storage.get('ifruit_t'), 'fixture');
    assert.match(p.ids['setup-msg'].textContent, /could not confirm/i);
    await p.ids['btn-unpair'].click();
    assert.equal(attempt, 2);
    assert.equal(p.storage.get('ifruit_t'), '');
    assert.equal(p.storage.get('ifruit_pin'), '');
    assert.match(p.ids['setup-msg'].textContent, /All devices unpaired/);
  }
});

test('reconnecting keeps setup open and forgetting is local and cancellable', async () => {
  const p = page();
  p.open();
  p.ids['btn-setup'].click();
  p.close();
  await p.advance(1000);
  assert.equal(p.ids.setup.hidden, false);
  p.window.confirm = () => false;
  await p.ids['btn-unpair'].click();
  p.ids['btn-forget'].click();
  assert.equal(p.storage.get('ifruit_t'), 'fixture');
  p.window.confirm = () => true;
  p.ids['btn-forget'].click();
  const count = p.requests.length;
  await p.advance(5000);
  assert.equal(p.requests.length, count);
  assert.ok(!p.requests.some(r => r.url === '/api/unpair'));
  assert.equal(p.storage.get('ifruit_t'), '');
  assert.equal(p.storage.get('ifruit_pin'), '');
  assert.equal(p.streams.at(-1), null);
  assert.equal(p.ids.setup.hidden, false);
});

test('only one unpair can run and late replies preserve another tab’s new credentials', async () => {
  let finish;
  const p = page(url => url === '/api/unpair' ? new Promise(resolve => { finish = resolve; }) : null);
  p.open();
  const pending = p.ids['btn-unpair'].click();
  await p.ids['btn-unpair'].click();
  p.ids['btn-forget'].click();
  assert.equal(p.storage.get('ifruit_t'), 'fixture');
  assert.equal(p.requests.filter(r => r.url === '/api/unpair').length, 1);
  p.storage.set('ifruit_t', 'new');
  finish({status:200,json:async () => ({ok:true,unpaired:true})});
  await pending;
  assert.equal(p.storage.get('ifruit_t'), 'new');
  assert.equal(p.storage.get('ifruit_pin'), 'fixture');
  assert.equal(p.streams.at(-1), null);
});

// All desktop setup fixtures use the same nodes for #id and getElementById.
function desktopDOM(fields, dialogs = {}) {
  function addEventListener(type, handler) { this['on' + type] = handler; }
  const element = () => ({
    addEventListener, children:[],
    append(...items) { this.children.push(...items); },
    replaceChildren(...items) { this.children=items; },
    setAttribute(name,value) { this[name]=value; }
  });
  const querySelector = key => fields[key] ??= element();
  return {
    document:{querySelector, getElementById:id=>querySelector('#'+id), createElement:element},
    window:{addEventListener, ...dialogs}
  };
}

test('install never requests access and switching QR types discards stale pairing state', async () => {
  const desktop = readFileSync(__dirname + '/../pengvin/ifruit-companion/native/assets/desktop.html','utf8');
  const fields = {}, calls = [];
  let tick, delayed, seconds = 59;
  vm.runInNewContext(desktop.split('<script>')[1].split('</script>')[0], {
    ...desktopDOM(fields),
    URL:{revokeObjectURL(){},createObjectURL:blob => blob},
    setInterval(fn){ tick=fn; },
    fetch:async (url, opts) => {
      calls.push(url);
      if (url === '/interfaces' || url === '/network') return {ok:true,json:async () => null};
      if (url === '/state') return new Promise(resolve => { delayed=resolve; });
      if (url === '/state?android=1') return {ok:true,json:async () => ({seconds})};
      assert.equal(opts.method,'POST');
      assert.equal(opts.headers['X-iFruit-Setup'],'1');
      return {ok:true,headers:{get:()=>url},blob:async () => url};
    }
  });
  const settle = () => new Promise(resolve => setImmediate(resolve));
  await settle();
  await tick();
  assert.deepEqual(calls,['/interfaces','/network','/install-qr']);
  assert.equal(fields['#qr'].src,'/install-qr');
  assert.equal(fields['#timer'].textContent,'');
  const web = fields['#new'].onclick();
  await settle();
  assert.equal(fields['#qr'].src,'/qr');
  await fields['#secure'].onclick();
  delayed({ok:true,json:async () => ({paired:true})});
  await web;
  assert.equal(fields['#secure'].ariaPressed,'true');
  assert.equal(fields['#qr'].src,'/secure-qr');
  assert.equal(fields['#qr'].hidden,false);
  assert.match(fields['#timer'].textContent,/0:59/);
  seconds=0;
  await tick();
  assert.equal(fields['#qr'].hidden,true);
  assert.match(fields['#status'].textContent,/expired/);
  await fields['#install'].onclick();
  await tick();
  assert.equal(calls.at(-1),'/install-qr');
  assert.equal(fields['#timer'].textContent,'');
});

test('desktop unpair confirms the action and ignores stale QR responses', async () => {
  const desktop = readFileSync(__dirname + '/../pengvin/ifruit-companion/native/assets/desktop.html','utf8');
  const fields = {}, calls = [];
  let allow = false, finishQR, response;
  vm.runInNewContext(desktop.split('<script>')[1].split('</script>')[0], {
    ...desktopDOM(fields, {confirm:() => allow}),
    URL:{revokeObjectURL(){},createObjectURL:() => 'qr'},
    setInterval(){},
    fetch: async url => {
      calls.push(url);
      if (url === '/install-qr') return new Promise(resolve => { finishQR = resolve; });
      if (url === '/unpair') return response;
      return {ok:true,json:async () => null};
    }
  });
  const click = fields['#unpair'].onclick;
  await click();
  assert.ok(!calls.includes('/unpair'));
  allow = true;
  response = {ok:true,status:200,json:async () => ({})};
  const pending = click();
  await click();
  await pending;
  assert.equal(calls.filter(c => c === '/unpair').length, 1);
  assert.match(fields['#status'].textContent, /could not confirm/i);
  finishQR({ok:true,blob:async () => ({})});
  await new Promise(resolve => setImmediate(resolve));
  assert.ok(fields['#qr'].hidden);
  response = {ok:true,status:200,json:async () => ({ok:true})};
  await click();
  assert.match(fields['#status'].textContent, /all devices unpaired/i);
  for (const key of ['#install','#new','#secure']) assert.equal(fields[key].disabled,true);
});

test('forget invalidates a pending save even while its status body is being read', async () => {
  let finish, ready;
  const reading = new Promise(resolve => { ready = resolve; });
  const p = page(url => url === '/api/status' ? {
    ok:true, status:200, json:() => new Promise(resolve => { finish = resolve; ready(); })
  } : null);
  p.open();
  p.ids['btn-setup'].click();
  p.ids['in-token'].value = 'replacement';
  p.ids['in-pin'].value = '1234';
  const pending = p.ids['setup-form'].submit({preventDefault() {}});
  await reading;
  p.ids['btn-forget'].click();
  finish({phone_visible:true});
  await pending;
  assert.equal(p.storage.get('ifruit_t'), '');
  assert.equal(p.storage.get('ifruit_pin'), '');
  assert.equal(p.ids.setup.hidden, false);
  assert.equal(p.streams.at(-1), null);
});

test('desktop port edit respects launcher settings and issues a fresh encrypted code only on success', async () => {
  const desktop = readFileSync(__dirname + '/../pengvin/ifruit-companion/native/assets/desktop.html','utf8')
    .replaceAll('PUBLIC_ADDRESS','192.168.1.8:8768');
  for (const locked of [true, false]) {
    const fields = {}, calls = [];
    let allow = false, busy = true;
    const state = port => ({address:'192.168.1.8:'+port,port,default:9768,locked});
    vm.runInNewContext(desktop.split('<script>')[1].split('</script>')[0], {
      ...desktopDOM(fields, {confirm:() => allow}),
      URL:{revokeObjectURL(){},createObjectURL:() => 'qr'},
      setInterval(){},
      fetch:async (url, options) => {
        calls.push(url);
        if (url === '/interfaces') return {ok:true,json:async () => []};
        if (url === '/network') return {ok:true,json:async () => ({android:state(9768)})};
        if (url.startsWith('/android-port?')) {
          assert.equal(options.method,'POST');
          assert.equal(options.headers['X-iFruit-Setup'],'1');
          return busy ? {ok:false,status:409} : {
            ok:true,json:async () => state(url.endsWith('default') ? 9768 : 50123)
          };
        }
        if (url === '/install-qr' || url === '/qr' || url === '/secure-qr') return {ok:true,headers:{get:()=>url},blob:async () => ({})};
        return {ok:true,json:async () => ({seconds:60})};
      }
    });
    await new Promise(resolve => setImmediate(resolve));
    const apply = fields['#apply-port'].onclick;
    const port = fields['#android-port'];
    assert.equal(port.value,9768);
    port.value='50123';
    await apply();
    assert.ok(!calls.some(url => url.startsWith('/android-port?')));
    allow=true;
    if (locked) {
      assert.ok(port.disabled && fields['#reset-port'].disabled);
      await apply();
      assert.ok(!calls.some(url => url.startsWith('/android-port?')));
      continue;
    }
    for (const bad of ['','80','8768','65536','1e4','hello']) {
      port.value=bad;
      await apply();
    }
    assert.ok(!calls.some(url => url.startsWith('/android-port?')));
    port.value='50123';
    await apply();
    assert.ok(!calls.includes('/secure-qr'));
    assert.match(fields['#port-result'].textContent,/unavailable/);
    busy=false;
    await apply();
    assert.equal(fields['#android-address'].textContent,state(50123).address);
    assert.match(fields['#status'].textContent,/Encrypted/);
    assert.equal(fields['#qr'].hidden,false);
    await fields['#reset-port'].onclick();
    assert.equal(fields['#android-address'].textContent,state(9768).address);
    assert.equal(calls.filter(url => url === '/secure-qr').length,2);
  }
});

test('desktop private links require explicit reveal and reject late responses and stale clipboard feedback', async () => {
  const html=readFileSync(__dirname+'/../pengvin/ifruit-companion/native/assets/desktop.html','utf8');
  const fields={}, {document, window}=desktopDOM(fields);
  const link='ifruit://pair?fixture';
  let tick, finish, writes=0, pendingCopy, replaced=false;
  vm.runInNewContext(html.split('<script>')[1].split('</script>')[0],{
    document,window,setInterval:fn=>{tick=fn;},
    navigator:{clipboard:{writeText:value=>{
      assert.equal(value,link);
      if(++writes===1)throw Error('denied');
      return new Promise(resolve=>{pendingCopy=resolve;});
    }}},
    URL:{revokeObjectURL(){},createObjectURL:()=> 'blob:test'},
    fetch:async(url,opts)=>{
      if(url==='/interfaces'||url==='/network')return {ok:true,json:async()=>null};
      if(url==='/state?android=1'){
        assert.equal(opts.headers['X-iFruit-Ticket'],'desktop-id');
        return {ok:true,json:async()=>({seconds:55,replaced})};
      }
      if(url==='/android-link'){
        assert.equal(opts.method,'POST');
        assert.equal(opts.headers['X-iFruit-Setup'],'1');
        assert.equal(opts.headers['X-iFruit-Ticket'],'desktop-id');
        return new Promise(resolve=>{finish=()=>resolve({ok:true,text:async()=>link});});
      }
      return {ok:true,headers:{get:()=> 'desktop-id'},blob:async()=>url};
    }
  });
  const input=fields['#pair-url'], result=fields['#link-result'];
  const reveal=fields['#reveal'], secure=fields['#secure'], copyButton=fields['#copy-link'];
  for(const button of [reveal,secure,copyButton,input,fields['#new']]){
    button.focus=()=>{document.activeElement=button;};
  }
  input.select=()=>{};
  await fields['#secure'].onclick();
  assert.equal(finish,undefined);
  const late=fields['#reveal'].onclick();
  await fields['#install'].onclick();
  finish();await late;
  assert.equal(input.value,'');
  assert.equal(fields['#pair-link'].hidden,true);
  await fields['#secure'].onclick();
  const show=async()=>{
    reveal.focus();
    const p=reveal.onclick();
    finish();await p;
    assert.equal(input.value,link);
    assert.equal(document.activeElement,input);
  };
  await show();
  assert.equal(writes,0);
  copyButton.focus();
  await copyButton.onclick();
  assert.match(result.textContent,/Copy blocked/);
  assert.equal(document.activeElement,input);
  document.hidden=true;document.onvisibilitychange();
  assert.equal(input.value,'');
  assert.equal(document.activeElement,reveal);
  document.hidden=false;
  await show();
  copyButton.focus();
  const copy=copyButton.onclick();
  replaced=true;await tick();
  pendingCopy();await copy;
  assert.equal(result.textContent,'');
  assert.equal(input.value,'');
  assert.equal(fields['#qr'].hidden,true);
  assert.match(fields['#status'].textContent,/replaced/);
  assert.equal(document.activeElement,secure);

  replaced=false;
  await secure.onclick();
  reveal.focus();
  const loading=reveal.onclick();
  assert.equal(reveal.ariaDisabled,'true');
  fields['#new'].focus();
  finish();await loading;
  assert.equal(reveal.ariaDisabled,'false');
  assert.equal(document.activeElement,fields['#new']);
  replaced=true;await tick();
  assert.equal(document.activeElement,fields['#new']);

  replaced=false;
  await secure.onclick();
  reveal.focus();
  const delayed=reveal.onclick();
  replaced=true;await tick();
  finish();await delayed;
  assert.equal(input.value,'');
  assert.equal(document.activeElement,secure);
});

const trip = {vehicle:true,remaining_ms:2800,vehicle_mps:20,ground_mps:4,distance:1200,bearing:-75,
  road_m:1720,turn:'right',turn_m:500};
function drivePage(gpsDom = false) {
  const p = page(null,{gpsDom});
  p.open();
  p.drive = (values={}, status={}) => p.message({t:'status',phone_visible:false,drive:{...trip,...values},...status});
  p.labels = () => ['speed','units','heading','range','detail'].map(k=>p.ids['drive-'+k].textContent);
  return p;
}

test('driving matches Android route choices and switches units without waking the phone', () => {
  const p = drivePage();
  p.drive();
  const card = p.ids.drive;
  assert.ok(!card.hidden);
  assert.deepEqual(p.labels(),['72','km/h','Turn right','500 m','1.7 km remaining']);
  let stopped=false;
  card.click({stopPropagation(){stopped=true;}});
  assert.ok(stopped && !p.sent.length && !p.requests.length);
  assert.equal(p.storage.get('ifruit_drive_miles'),'1');
  assert.deepEqual(p.labels(),['45','mph','Turn right','0.31 mi','1.07 mi remaining']);
  assert.match(card['aria-label'],/45 miles per hour.*Turn right.*0.31 mi.*kilometres/);
  p.drive({turn:'keep_left',turn_m:30,vehicle_mps:151});
  assert.deepEqual(p.labels(),['9','Est. mph','Keep left','98 ft','1.07 mi remaining']);
  p.drive({turn:'u_turn',turn_m:0,vehicle_mps:0});
  assert.deepEqual(p.labels(),['0','mph','U-turn','0 ft','1.07 mi remaining']);
  p.drive({road_m:null,ground_mps:121,vehicle_mps:null});
  assert.deepEqual(p.labels(),['—','mph','Direct to pin','0.75 mi','Left']);
  assert.match(card['aria-label'],/Speed unavailable/);
});

test('untrusted or missing guidance cannot manufacture a turn, speed or arrival', () => {
  const p = drivePage();
  for (const fields of [{turn:'constructor'},{turn:['left']},{turn_m:-1},{turn_m:1900},{turn_m:null}]) {
    p.drive(fields);
    assert.deepEqual(p.labels().slice(2),['Follow route','1.7 km','Remaining']);
  }
  p.drive({distance:25,road_m:130,turn:'left',turn_m:12});
  assert.equal(p.labels()[2],'Turn left');
  p.drive({distance:25,road_m:20});
  assert.deepEqual(p.labels().slice(2),['Arrived','At waypoint','Within 35 m']);
  p.drive({bearing:null,vehicle_mps:'42',ground_mps:false});
  assert.deepEqual(p.labels(),['—','km/h','Navigation','Set a waypoint','On the game map']);
  p.drive({distance:100000});
  assert.equal(p.labels()[2],'Navigation');
  p.drive({turn:'keep_right'});
  assert.equal(p.labels()[2],'Keep right');
});

test('driving deadlines survive unit changes and video failure but clear on exit or socket loss', async () => {
  const p = drivePage();
  const card=p.ids.drive;
  p.drive({remaining_ms:100});
  assert.equal(p.ids['status-text'].textContent,'Waiting for phone controls…');
  await p.advance(80);
  p.drive({remaining_ms:300});
  p.ids.screen.onerror();
  await p.advance(150);
  card.click({stopPropagation(){}});
  assert.ok(!card.hidden);
  await p.advance(150);
  assert.ok(card.hidden);
  assert.equal(p.ids['drive-range'].textContent,'');
  assert.equal(p.ids['status-text'].textContent,'Waiting for the game…');
  p.message({t:'pong'});
  for (const fields of [{remaining_ms:0},{remaining_ms:'999'},{remaining_ms:undefined},{vehicle:1}]) {
    p.drive(fields);assert.ok(card.hidden);
  }
  p.drive({remaining_ms:90000});
  await p.advance(3499);
  assert.ok(!card.hidden);
  await p.advance(1);
  assert.ok(card.hidden);
  p.message({t:'pong'});
  p.drive({}, {phone_visible:true});assert.ok(card.hidden);
  p.drive();assert.ok(!card.hidden);
  p.drive({vehicle:false});assert.ok(card.hidden);
  p.drive();
  p.message({t:'status',phone_visible:false});assert.ok(card.hidden);
  p.drive();p.close();assert.ok(card.hidden);
});

test('browser dashboard opt-out, page hide and forget all retire the visible reading', () => {
  const p=drivePage(), box=p.ids['drive-enabled'];
  p.drive();
  box.checked=false;box.change();
  p.drive();assert.ok(p.ids.drive.hidden);
  assert.equal(p.storage.get('ifruit_drive_enabled'),'0');
  box.checked=true;box.change();
  p.drive();assert.ok(!p.ids.drive.hidden);
  p.window.pagehide();assert.ok(p.ids.drive.hidden);
  p.window.pageshow();p.open();p.drive();p.ids['btn-forget'].click();
  assert.ok(p.ids.drive.hidden);
});

test('replay nine live browser interruptions on PengVIn and Vodka', async () => {
  const trials = require('../docs/web-drive-gaps.json');
  assert.equal(trials.length, 9);
  for (const trial of trials) {
    const p = drivePage(), socket = p.socket();
    const check = ({drive, label}) => {
      p.message({t:'status', game_hooked:true, phone_visible:false, drive});
      assert.equal(p.ids.drive.hidden, !label);
      assert.equal(p.ids.drive['aria-label'] ?? '', label, trial.runner + ' ' + trial.trial);
    };
    check(trial.before);
    await p.advance(trial.hold_ms);
    assert.ok(p.ids.drive.hidden && !p.ids.drive['aria-label']);
    if (trial.trial === 'forward-long') {
      assert.equal(socket.readyState, 3);
      assert.notEqual(p.socket(), socket);
      p.open();
    } else {
      assert.equal(p.socket(), socket);
      // The game kept moving. Feed a held status before the ordered pong.
      check(trial.during);
      p.message({t:'pong'});
    }
    check(trial.after);
    if (trial.trial === 'exit') check(trial.reentered);
  }
});

test('a delayed turn cannot return before the driving ping reply', async () => {
  const p=drivePage(), socket=p.socket();
  p.drive();
  await p.advance(2800);
  assert.ok(p.ids.drive.hidden);
  p.drive();
  assert.ok(p.ids.drive.hidden, 'expired turn returned from backlog');
  assert.deepEqual(p.sent, [{t:'ping'}]);
  p.message({t:'pong'});
  assert.ok(p.ids.drive.hidden);
  p.drive({turn:'left',turn_m:90});
  assert.equal(p.labels()[2], 'Turn left');
  assert.equal(p.socket(), socket);
  p.drive({vehicle:false});
  await p.advance(3500);
  assert.equal(p.sent.length, 1, 'exit should leave only the normal idle timer');
});

test('queued updates cannot extend the driving probe or block HTTP fallback', async () => {
  const p=page(()=>({ok:true,json:async()=>({drive:{...trip,turn:'left'}})}));
  p.open();
  const socket=p.socket();
  const old=()=>p.message({t:'status',phone_visible:false,drive:trip});
  old();
  await p.advance(2800);
  for(let i=0;i<4;i++) {
    old();
    await p.advance(500);
    assert.ok(p.ids.drive.hidden);
  }
  assert.equal(socket.readyState,3);
  await p.advance(1500);
  assert.equal(p.requests.filter(r=>r.url==='/api/status').length,1);
  assert.equal(p.ids['drive-heading'].textContent,'Turn left');
});

test('a busy browser can dispatch an old turn before its overdue expiry timer', () => {
  const p=drivePage();
  p.drive();
  p.stall(3400);
  p.drive();
  assert.ok(p.ids.drive.hidden);
  assert.deepEqual(p.sent,[{t:'ping'}]);
  p.stall(2100);
  const socket=p.socket();
  p.message({t:'pong'});
  assert.equal(socket.readyState,3, 'late pong revived a timed-out socket');
});

test('an earlier idle pong cannot release queued directions after expiry', async () => {
  const p=drivePage();
  await p.advance(4000);
  p.drive({remaining_ms:300});
  await p.advance(310);
  p.message({t:'pong'});
  p.drive();
  assert.ok(p.ids.drive.hidden);
  p.message({t:'pong'});
  p.drive();
  assert.ok(!p.ids.drive.hidden);
  assert.deepEqual(p.sent,[{t:'ping'},{t:'ping'}]);
});

test('a new reading postpones the check and hiding the tab retires it', async () => {
  const p=drivePage();
  p.drive();
  await p.advance(2600);
  p.drive();
  await p.advance(500);
  assert.ok(!p.ids.drive.hidden && !p.sent.length);
  await p.advance(2300);
  assert.deepEqual(p.sent,[{t:'ping'}]);
  p.hide(true);
  await p.advance(6500);
  assert.equal(p.requests.length,0);
  p.hide(false);p.open();p.drive();
  assert.ok(!p.ids.drive.hidden);
});

test('HTTP drive readings survive failed socket retries and expire against the request start', async () => {
  const p = page(()=>({ok:true,json:async()=>({drive:trip})}));
  p.close();
  await p.advance(1500);
  assert.ok(!p.ids.drive.hidden);
  p.close(); // The attempted WebSocket never opened.
  assert.ok(!p.ids.drive.hidden);
  let resolve;
  const q=page(()=>new Promise(r=>{resolve=r;}));
  const pending=q.advance(1500);
  await q.advance(3000);
  resolve({ok:true,json:async()=>({drive:trip})});
  await pending;
  assert.ok(q.ids.drive.hidden);
});

test('socket idle checks accept pong, recover from silence and stop on forget', async () => {
  const p = page();
  p.open();
  await p.advance(4000);
  assert.deepEqual(p.sent, [{t:'ping'}]);
  p.message({t:'pong'});
  await p.advance(3999);
  assert.equal(p.sent.length, 1);
  await p.advance(2001);
  await p.advance(1500);
  assert.equal(p.requests.length, 1);
  assert.equal(p.requests[0].url, '/api/status');
  p.open();
  p.ids['btn-forget'].click();
  await p.advance(10000);
  assert.equal(p.requests.length, 1);
  assert.equal(p.sent.length, 2);
});

function part(bytes) {
  return Buffer.concat([Buffer.from('--frame\r\nContent-Type: image/jpeg\r\nContent-Length: '+bytes.length+'\r\n\r\n'),
    bytes, Buffer.from('\r\n')]);
}

test('jpeg-v1 handles every split, multiple frames, and a stationary last frame', () => {
  const makeReader = vm.runInNewContext(source.slice(source.indexOf('function jpegReader('),
    source.indexOf('async function readVideo(')) + '\njpegReader');
  const first = Buffer.from([255,216,13,10,45,45,255,217]), last = Buffer.from([42]);
  const bytes = Buffer.concat([Buffer.from('\r\n'), part(first), part(last).subarray(0,-2)]);
  for (let i = 0; i <= bytes.length; ++i) {
    const seen = [];
    const read = makeReader(b => seen.push(Buffer.from(b)));
    read(bytes.subarray(0,i));
    read(bytes.subarray(i));
    assert.deepEqual(seen,[first,last]);
  }
  for (const length of ['0','-1','4194305','1.2','1\r\nContent-Length: 2']) {
    assert.throws(() => makeReader(()=>{})(Buffer.from(
      '--frame\r\nContent-Type: image/jpeg\r\nContent-Length: '+length+'\r\n\r\n')), /Invalid frame/);
  }
  assert.throws(() => makeReader(()=>{})(Buffer.alloc(257)), /Oversized/);
});

test('slow browser decodes skip superseded pictures and revoke all blob URLs on EOF and forget', async () => {
  const revoked=[], signals=[], bodies=[];
  const p = page(null, {
    AbortController, ReadableStream, Blob,
    URL:{createObjectURL:blob=>'blob:'+blob.size,revokeObjectURL:url=>revoked.push(url)},
    fetch:async (url, {signal,headers})=>{
      assert.equal(url,'/stream');
      assert.equal(headers.Accept,'application/octet-stream');
      assert.equal(headers.Authorization,'Bearer fixture:fixture');
      signals.push(signal);
      return {ok:true,body:new ReadableStream({start(controller){bodies.push(controller)}})};
    }
  });
  const tick = () => new Promise(setImmediate);
  bodies[0].enqueue(Buffer.concat([1,2,3].map(n=>part(Buffer.alloc(n)))));
  await tick();
  assert.deepEqual(p.streams,['blob:1']);
  p.open();
  assert.deepEqual(p.streams,['blob:1','blob:3']);
  p.ids.screen.pointerdown(first);
  bodies[0].close();
  await tick();
  p.ids.screen.pointerup(first);
  assert.deepEqual(p.sent, [
    {t:'touch', x:.25, y:.25, down:1},
    {t:'touch', x:.25, y:.25, down:0, cancel:1}
  ]);
  assert(signals[0].aborted && p.ids.screen.hidden);
  assert.deepEqual(revoked,['blob:1','blob:3']);
  await p.advance(350);
  bodies[1].enqueue(part(Buffer.alloc(4)));
  await tick();
  const stale = p.ids.screen.onload;
  p.ids['btn-forget'].click();
  stale();
  bodies[1].close();
  await tick();
  await p.advance(8000);
  assert(signals[1].aborted && p.ids.screen.hidden);
  assert.deepEqual(revoked,['blob:1','blob:3','blob:4']);
  assert.equal(signals.length,2);
});

test('hidden pages drop both connections and cancel the old drag before a single fresh resume', async () => {
  const p = page(); p.open();
  const socket = p.socket(), oldLoad = p.ids.screen.onload;
  p.ids.screen.pointerdown(first);
  p.hide(true);
  p.window.pagehide();
  p.window.pageshow(); // The restored page may still be in the background.
  oldLoad();
  await p.advance(10000);
  assert.equal(socket.readyState,3);
  assert.equal(p.streams.at(-1),null);
  assert(p.ids.screen.hidden);
  assert.deepEqual(p.sent,[{t:'touch',x:.25,y:.25,down:1},{t:'touch',x:.25,y:.25,down:0,cancel:1}]);
  p.hide(false);
  p.window.pageshow();
  p.ids.standby.click();
  p.ids['standby-messages'].click({stopPropagation(){}});
  assert.equal(p.requests.length,0);
  assert.equal(p.streams.filter(Boolean).length,2);
  assert.notEqual(socket,p.socket());
  p.ids.screen.onload();
  assert(p.ids.screen.hidden,'a frame alone cannot restore the previous control state');
  p.open();
  assert(!p.ids.screen.hidden);
  p.ids.screen.pointerup(first);
  assert.equal(p.sent.length,2);
});

test('hidden retry, in-flight HTTP status and a pairing forgotten elsewhere cannot restart a page', async () => {
  let finish;
  const p=page(()=>new Promise(resolve=>{finish=resolve}));
  const pending=p.advance(1500);
  p.ids.screen.onerror();
  p.close();
  p.hide(true);
  finish({ok:true,json:async()=>({drive:trip})});
  await pending;
  await p.advance(9000);
  assert(p.ids.drive.hidden && p.ids.screen.hidden);
  assert.equal(p.requests.length,1);
  p.storage.set('ifruit_t','');
  p.storage.set('ifruit_pin','');
  p.hide(false);
  await p.advance(6000);
  assert(!p.ids.setup.hidden);
  assert.equal(p.requests.length,1);
  assert.equal(p.streams.filter(Boolean).length,1);
});

test('return to a backgrounded setup preserves edits and accepts a new route on the first snapshot', () => {
  const p=drivePage();
  p.drive();
  p.ids['standby-setup'].click({stopPropagation(){}});
  p.ids['in-token'].value='unsaved';
  p.hide(true);
  p.hide(false);
  assert(!p.ids.setup.hidden && p.ids.drive.hidden);
  assert.equal(p.ids['in-token'].value,'unsaved');
  p.open();
  p.drive({turn:'left'});
  assert.equal(p.ids['drive-heading'].textContent,'Turn left');
});

for (const status of [401,403]) {
  test('status '+status+' stops background retries and preserves pairing until a replacement is accepted', async () => {
    let blocked=true;
    const p=page(()=>blocked?{ok:false,status}:{ok:true,json:async()=>({game_hooked:true})});
    p.close();
    await p.advance(1500);
    assert.match(p.ids['setup-msg'].textContent,/rejected/i);
    assert(!p.ids.setup.hidden && p.ids.screen.hidden && p.ids.drive.hidden);
    assert.equal(p.storage.get('ifruit_t'),'fixture');
    assert.equal(p.streams.at(-1),null);
    p.hide(true);p.hide(false);
    await p.advance(9000);
    assert.equal(p.requests.length,1);
    assert.equal(p.streams.filter(Boolean).length,1);
    blocked=false;
    p.ids['standby-setup'].click({stopPropagation(){}});
    p.ids['in-token'].value='replacement';
    p.ids['in-pin'].value='1234';
    await p.ids['setup-form'].submit({preventDefault() {}});
    p.open();
    assert(p.ids.setup.hidden && !p.ids.screen.hidden);
    assert.equal(p.storage.get('ifruit_t'),'replacement');
  });
}

test('a video rejection closes the live control socket but a late rejection cannot retire its replacement', async () => {
  let rejectOld;
  const p=page(null,{AbortController, ReadableStream,
    fetch:async url=>url==='/stream'?new Promise(resolve=>{rejectOld=resolve}):
      {ok:true,json:async()=>({game_hooked:true})}});
  p.open();
  const old=rejectOld;
  p.hide(true);p.hide(false);
  p.open();
  old({ok:false,status:401});
  await new Promise(setImmediate);
  assert(p.ids.setup.hidden && !p.ids.screen.hidden);
  rejectOld({ok:false,status:403});
  await new Promise(setImmediate);
  assert(p.ids.screen.hidden && !p.ids.setup.hidden);
  assert.equal(p.socket().readyState,3);
  assert.match(p.ids['setup-msg'].textContent,/rejected/i);
});

test('closing Gallery discards late lists even when the next visit has already loaded', async () => {
  let release;
  const first = new Promise(resolve => { release = resolve; });
  let visits = 0;
  const p = page(url => {
    if (url === '/api/gallery') {
      return ++visits === 1 ? first : {ok:true, json:async () => ({photos:[]})};
    }
  });
  const old = p.ids['btn-gallery'].click();
  const list = p.requests.find(r => r.url === '/api/gallery');
  p.ids['close-gallery'].click();
  assert.equal(list.options.signal.aborted, true);
  await p.ids['btn-gallery'].click();
  release({ok:true, json:async () => ({photos:[{name:'GA811_1'}]})});
  await old;
  assert.equal(p.ids['gallery-msg'].textContent, 'No photos yet');
  assert.equal(p.ids['gallery-bg'].hidden, false);
});

test('a malformed Gallery response does not look like an empty collection', async () => {
  const p = page(url => url === '/api/gallery' && {ok:true, json:async () => []});
  await p.ids['btn-gallery'].click();
  assert.equal(p.ids['gallery-msg'].textContent, 'Could not load gallery');
});

test('desktop GPS drops a pending crop on close and keeps a rejected preview available for retry', async () => {
  const desktop=readFileSync(__dirname+'/../pengvin/ifruit-companion/native/assets/desktop.html','utf8');
  const fields={}, dom=desktopDOM(fields), sent=[], draws=[];
  const ui=id=>dom.document.getElementById('gps-'+id);
  const screenshot={type:'image/png'}, jpeg={type:'image/jpeg',size:1024};
  let closed=0, encoded, status=413;
  const bitmap={width:5120,height:3200,close(){closed++;}};
  vm.runInNewContext(desktop.split('<script>')[1].split('</script>')[0],{
    ...dom, setInterval(){}, URL:{revokeObjectURL(){},createObjectURL:()=> 'blob:test'},
    createImageBitmap:async file=>{assert.equal(file,screenshot);return bitmap;},
    fetch:async(url,options)=>{
      if(url==='/interfaces'||url==='/network')return {ok:true,json:async()=>null};
      if(url==='/install-qr')return {ok:true,blob:async()=>null};
      sent.push({url,options});
      return {status};
    }
  });
  const preview=ui('preview'), panel=ui('map');
  preview.getContext=()=>({drawImage(...args){draws.push(args);}});
  preview.toBlob=done=>{encoded=done;};
  async function select(){
    panel.open=true;
    ui('file').files=[screenshot];
    ui('file').onchange();
    await new Promise(resolve=>setImmediate(resolve));
    assert.equal(ui('editor').hidden,false);
    assert.deepEqual(draws.at(-1),[bitmap,1344,384,2432,2432,0,0,2048,2048]);
  }
  await select();
  assert.equal(sent.length,0);
  const pending=ui('approve').onclick();
  panel.open=false;
  panel.ontoggle();
  encoded(jpeg);
  await pending;
  assert.equal(sent.length,0);
  assert.equal(closed,1);
  assert.equal(preview.width,0);
  await select();
  preview.toBlob=done=>done(jpeg);
  await ui('approve').onclick();
  assert.match(ui('result').textContent,/could not save/i);
  assert.equal(ui('editor').hidden,false);
  assert.equal(ui('controls').disabled,false);
  status=204;
  await ui('approve').onclick();
  assert.equal(sent.length,2);
  for(const {url,options} of sent){
    assert.equal(url,'/gps-map');
    assert.equal(options.method,'POST');
    assert.equal(options.headers['X-iFruit-Setup'],'1');
    assert.equal(options.redirect,'error');
    assert.equal(options.body,jpeg);
  }
  assert.equal(ui('editor').hidden,true);
  assert.equal(closed,2);
  await select();
  dom.window.onpagehide();
  assert.equal(closed,3);
  assert.equal(preview.width,0);
  assert.equal(sent.length,2);
});

test('desktop device list renames and revokes exactly one pairing, with explicit acknowledgement', async () => {
  const desktop=readFileSync(__dirname+'/../pengvin/ifruit-companion/native/assets/desktop.html','utf8');
  const fields={}, calls=[];
  const records=[
    {id:'abcd0123456789abcdef1234',name:'Same model',kind:'android',pairedAt:1700000000,active:true},
    {id:'dddd0123456789abcdef1234',name:'Same model',kind:'android',pairedAt:1700000000,active:false}
  ];
  let allow=false, confirmed=false;
  vm.runInNewContext(desktop.split('<script>')[1].split('</script>')[0],{
    ...desktopDOM(fields,{confirm:()=>allow,prompt:()=>'<b>Tablet</b>'}),
    URL:{revokeObjectURL(){},createObjectURL:()=> 'blob:test'},
    fetch:async(url,opts)=>{
      if(url==='/interfaces'||url==='/network')return {ok:true,json:async()=>null};
      if(url==='/install-qr')return {ok:true,blob:async()=>null};
      assert.equal(opts.method,'POST');
      assert.equal(opts.headers['X-iFruit-Setup'],'1');
      calls.push(url);
      let reply;
      if(url==='/devices')reply={devices:records.map(d=>({...d}))};
      else if(url==='/devices/rename?id='+records[1].id){
        records[1].name=opts.body;
        reply={ok:true,renamed:true};
      }else if(url==='/devices/revoke?id='+records[1].id){
        if(confirmed)records.pop();
        reply=confirmed?{ok:true,revoked:true}:{ok:true};
      }else throw Error('unexpected device action');
      return {ok:true,status:200,json:async()=>reply};
    },setInterval(){}
  });
  assert.equal(typeof fields['#devices-panel']?.ontoggle,'function');
  fields['#devices-panel'].open=true;
  await fields['#devices-panel'].ontoggle();
  const rows=()=>fields['#device-list'].children;
  const nodes=e=>[e,...e.children.flatMap(nodes)];
  const label=n=>nodes(rows()[n]).map(el=>el.textContent).join(' ');
  const click=text=>nodes(rows()[1]).find(el=>el.textContent===text).onclick();
  assert.equal(rows().length,2);
  assert.match(label(0),/ABCD01/i);
  assert.match(label(1),/DDDD01/i);
  await click('Rename');
  assert.match(label(1),/<b>Tablet<\/b>/);
  await click('Revoke');
  assert.ok(!calls.some(url=>url.startsWith('/devices/revoke')));
  allow=true;
  await click('Revoke');
  assert.match(fields['#device-result'].textContent,/could not confirm/i);
  assert.equal(rows().length,2);
  confirmed=true;
  await click('Revoke');
  assert.equal(rows().length,1);
  assert.match(label(0),/ABCD01/i);
  assert.match(fields['#device-result'].textContent,/revoked/i);
});

const gpsFrame = {t:'gps',revision:15,ttl_ms:1300,heading:270,pin:null,
  route:[[0,0],[80,80]],places:[{name:'Garage',x:125,y:32},{name:'Shop',x:-200,y:140}]};
function openGPS() {
  const p=drivePage(true);
  p.drive();
  assert.ok(p.ids['gps-open'].hidden);
  p.drive({}, {interactive_gps:true});
  p.ids['gps-open'].click();
  assert.deepEqual(p.sent,[{t:'gps',action:'map'}]);
  p.message(gpsFrame);
  return p;
}
test('GPS sends only a confirmed selection with the revision the player chose', async () => {
  const p=openGPS(), ui=p.ids;
  ui['gps-map'].click({clientX:270,clientY:180});
  assert.equal(p.sent.length,1);
  await p.advance(520);
  p.message({...gpsFrame,revision:17});
  ui['gps-set'].click();
  assert.deepEqual(p.sent.at(-1),{t:'gps',action:'set',x:250,y:250,revision:15});
  const count=p.sent.length;
  ui['gps-set'].click();
  assert.equal(p.sent.length,count);
  p.message({...gpsFrame,revision:22,pin:[245,249]});
  ui['gps-clear'].click();
  assert.equal(p.sent.length,count);
  ui['gps-set'].click();
  assert.deepEqual(p.sent.at(-1),{t:'gps',action:'clear',revision:22});
  p.hide(true);
  assert.ok(ui.gps.hidden);
});
test('GPS search narrows the list and expired or superseded selections cannot change a waypoint', async () => {
  const p=openGPS(), ui=p.ids;
  ui['gps-find'].value='gar';
  ui['gps-find'].input();
  const results=ui['gps-results'].children;
  assert.equal(results.length,1);
  assert.match(results[0].textContent,/Garage/);
  results[0].click();
  p.stall(1500);
  ui['gps-set'].click();
  assert.equal(p.sent.length,1);
  p.message(gpsFrame);
  ui['gps-map'].click({clientX:240,clientY:95});
  p.drive({}, {interactive_gps:true,phone_visible:true});
  assert.ok(ui.gps.hidden);
  ui['gps-set'].click();
  assert.equal(p.sent.length,1);
});
test('GPS shows a valid second maneuver and clears it after a route change', () => {
  const p=drivePage();
  p.drive({then:'left',then_m:60});
  assert.match(p.labels()[4],/Then turn left in 60 m/);
  p.drive({then:'unknown',then_m:40});
  assert.equal(p.labels()[4],'1.7 km remaining');
});

test('a paired browser shows its reference and forgets it on local removal or manual replacement',async()=>{
  for(const clear of ['manual','forget']) {
    const {fields,storage}=mobileSetup('#'+'a'.repeat(32),true);
    await fields['#web'].onclick();
    const p=page(null,{localStorage:{getItem:key=>storage.get(key),setItem:(k,v)=>storage.set(k,v)}});
    p.open();
    p.ids['btn-setup'].click();
    assert.match(p.ids['device-reference']?.textContent||'',/Device reference · ab1234/);
    if(clear==='manual') {
      p.ids['in-token'].value='another pairing';
      await p.ids['setup-form'].submit({preventDefault(){}});
    } else p.ids['btn-forget'].click();
    assert.equal(p.ids['device-reference'].textContent,'');
    assert.equal(storage.get('ifruit_device_ref'),'');
  }
});

function makeIfv1Packet(flags, codec, routeId, ptsUs, payload) {
  const out = new Uint8Array(24 + payload.length);
  out[0] = 73; out[1] = 70; out[2] = 86; out[3] = 49;
  const view = new DataView(out.buffer);
  view.setUint16(4, flags, true);
  out[6] = codec;
  view.setUint32(8, routeId, true);
  view.setUint32(12, ptsUs >>> 0, true);
  view.setUint32(16, Math.floor(ptsUs / 4294967296) >>> 0, true);
  view.setUint32(20, payload.length, true);
  out.set(payload, 24);
  return out;
}

function byteStream(chunks) {
  let i = 0;
  return {
    getReader() {
      return {
        async read() {
          if (i >= chunks.length) return {done: true, value: undefined};
          return {done: false, value: chunks[i++]};
        }
      };
    }
  };
}

test('web client does not opt into H.264 by default', async () => {
  const p = page(null, {ReadableStream: class {}});
  p.open();
  await p.advance(0);
  const streamReq = p.requests.find(r => r.url === '/stream');
  assert.ok(streamReq, 'expected /stream request');
  assert.equal(streamReq.options.headers['X-iFruit-Video'], undefined);
});

test('web client decodes split IFV1 H.264 frames via WebCodecs, closes VideoFrames, and falls back on error', async () => {
  const decoded = [];
  let closed = 0, configured = 0, triggerErr = null;
  class MockChunk {
    constructor(init) { Object.assign(this, init); }
  }
  class MockDecoder {
    constructor(init) { this.output = init.output; this.error = init.error; }
    configure(cfg) { configured++; this.cfg = cfg; }
    decode(chunk) {
      decoded.push(chunk);
      this.output({displayWidth: 512, displayHeight: 1024, close() { closed++; }});
      if (triggerErr) this.error(triggerErr);
    }
    close() {}
  }

  const pframe = makeIfv1Packet(2, 1, 7, 1000, new Uint8Array([0,0,0,1,0x41,1]));
  const idr = makeIfv1Packet(3, 1, 7, 2000, new Uint8Array([0,0,0,1,0x65,2,3]));
  const delta = makeIfv1Packet(2, 1, 7, 3000, new Uint8Array([0,0,0,1,0x41,4]));
  const combined = new Uint8Array(pframe.length + idr.length + delta.length);
  combined.set(pframe, 0);
  combined.set(idr, pframe.length);
  combined.set(delta, pframe.length + idr.length);
  // Split across arbitrary header/payload boundaries.
  const chunks = [combined.subarray(0, 7), combined.subarray(7, 31), combined.subarray(31)];

  let streamCalls = 0;
  const p = page(url => {
    if (url === '/stream') {
      streamCalls++;
      if (streamCalls <= 2) {
        return {
          ok: true, status: 200,
          headers: {get: k => k.toLowerCase() === 'x-ifruit-framing' ? 'ifv1' : 'avc-v1'},
          body: byteStream(chunks)
        };
      }
      return {ok: true, status: 200, headers: {get: () => 'jpeg-v1'}, body: byteStream([])};
    }
    return null;
  }, {
    ReadableStream: class {},
    VideoDecoder: MockDecoder,
    EncodedVideoChunk: MockChunk,
    localStorage: {getItem: k => k === 'ifruit_avc' ? '1' : 'fixture', setItem() {}}
  });

  const flush = () => new Promise(r => setImmediate(r));
  await flush();
  assert.equal(p.requests.find(r => r.url === '/stream').options.headers['X-iFruit-Video'], 'avc-v1');
  assert.equal(configured, 1);
  // Initial P-frame before IDR must be skipped.
  assert.equal(decoded.length, 2);
  assert.equal(decoded[0].type, 'key');
  assert.equal(decoded[0].timestamp, 2000);
  assert.equal(decoded[1].type, 'delta');
  assert.equal(closed, 2);

  // Trigger a WebCodecs error and verify reconnect falls back to jpeg-v1 without X-iFruit-Video.
  triggerErr = new Error('decoder boom');
  await p.advance(400);
  await flush();
  const lastStream = p.requests.filter(r => r.url === '/stream').at(-1);
  assert.ok(lastStream);
  await p.advance(1000);
  await flush();
  const fallbackStream = p.requests.filter(r => r.url === '/stream').at(-1);
  assert.equal(fallbackStream.options.headers['X-iFruit-Video'], undefined);
});
