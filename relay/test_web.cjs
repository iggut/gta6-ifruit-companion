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
        contains: name => classes.has(name),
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
  const buttons = {}, cameras = {}, window = element();
  for (const [, btn] of html.matchAll(/<button data-btn="([A-Z]+)">/g)) {
    buttons[btn] = {...element(), dataset:{btn}};
  }
  for (const [, cam] of html.matchAll(/data-cam="([a-z_]+)"/g)) {
    cameras[cam] = {...element(), dataset:{cam}};
  }
  vm.runInNewContext(source, {
    document:{getElementById:id => ids[id] ??= element(),
      querySelectorAll:selector => selector === '[data-btn]' ? Object.values(buttons)
        : selector === '[data-cam]' ? Object.values(cameras) : []},
    window, location:{hash:'', protocol:'http:', host:'localhost'},
    localStorage:{getItem:() => 'fixture', setItem() {}},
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
  return {ids, buttons, cameras, window, advance, open, close:() => ws.close(), message, sent, requests, streams};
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
