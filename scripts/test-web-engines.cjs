// Optional Linux release test. Requires Playwright browsers and ws.
// Everything runs on loopback with disposable credentials and profiles.
const fs = require('node:fs'),
  http = require('node:http'),
  { spawn } = require('node:child_process');
const { once } = require('node:events'),
  { WebSocketServer } = require('ws'),
  pw = require('playwright');
const path = require('node:path'),
  assert = require('node:assert/strict');
const base = path.resolve(__dirname, '..');
const images = ['home', 'snapmatic-comments'].map((name) =>
  fs.readFileSync(base + '/docs/images/screenshot-pengvin-' + name + '.jpg'),
);
const creds = { token: 'fixture-0123456789', pin: '0123' };
const fixture = () => {
  const state = {
    streams: 0,
    denied: 0,
    open: 0,
    pings: 0,
    polls: 0,
    actions: [],
    frames: 0,
    visible: false,
    video: new Set(),
  };
  const status = () => ({
    t: 'status',
    game_hooked: true,
    phone_visible: state.visible,
    frames: state.frames,
    drive: {
      vehicle: true,
      remaining_ms: 2947,
      vehicle_mps: 14.80684,
      distance: 138.25,
      bearing: 31,
      road_m: 415.343,
      turn: state.turn || 'right',
      turn_m: 98.873,
    },
  });
  const game = http.createServer((req, res) => {
    if (req.method === 'POST') state.actions.push(req.url.split('?')[0]);
    if (state.reject || req.headers.authorization !== 'Bearer ' + creds.token + ':' + creds.pin) {
      ++state.denied;
      res.writeHead(401);
      res.end();
      return;
    }
    if (req.url === '/api/status') {
      ++state.polls;
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify(status()));
    } else if (req.url === '/api/gallery') {
      res.writeHead(200, { 'Content-Type': 'application/json' });
      res.end(JSON.stringify({ photos: [{ name: 'GA811_1' }, { name: 'GA411_2' }] }));
    } else if (req.url.startsWith('/api/gallery/photo?')) {
      const name = new URL(req.url, 'http://localhost').searchParams.get('name');
      state.photoRequests++;
      const idx = ['GA811_1', 'GA411_2'].indexOf(name);
      if (idx < 0) return res.writeHead(404).end();
      const deliver = () => {
        res.writeHead(200, { 'Content-Type': 'image/jpeg', 'Cache-Control': 'no-store' });
        res.end(images[idx]);
      };
      if (idx === 0 && state.pendingPhotos) state.pendingPhotos.push(deliver);
      else deliver();
    } else if (req.url === '/stream' && req.headers.accept === 'application/octet-stream') {
      ++state.streams;
      res.writeHead(200, {
        'Content-Type': 'multipart/x-mixed-replace; boundary=frame',
        'X-iFruit-Framing': 'jpeg-v1',
        'Cache-Control': 'no-store',
      });
      state.video.add(res);
      const clock = setInterval(() => {
        if (state.still) return;
        const image = images[state.frames++ % 2];
        if (state.muted === res) return;
        res.write('--frame\r\nContent-Type: image/jpeg\r\nContent-Length: ' + image.length + '\r\n\r\n');
        res.write(image);
        res.write('\r\n');
      }, 100);
      res.on('close', () => {
        clearInterval(clock);
        state.video.delete(res);
      });
    } else {
      res.writeHead(404);
      res.end();
    }
  });
  const wss = new WebSocketServer({ noServer: true });
  game.on('upgrade', (req, socket, head) => {
    if (state.httpOnly || state.reject) return socket.destroy();
    wss.handleUpgrade(req, socket, head, (ws) => {
      state.open++;
      ws.send(JSON.stringify(status()));
      ws.on('message', (raw) => {
        const type = JSON.parse(raw).t;
        if (type !== 'ping') state.actions.push(type);
        else {
          ++state.pings;
          if (!state.httpOnly) ws.send('{"t":"pong"}');
        }
      });
      ws.on('error', () => {});
      const clock = setInterval(() => {
        if (!state.quiet) {
          ws.send(JSON.stringify(status()));
        }
      }, 150);
      ws.on('close', () => clearInterval(clock));
    });
  });
  return { game, state, wss };
};
async function checkGallery(page, state) {
  // Hold all responses for the first photo until Next has displayed the second.
  state.photoRequests = 0;
  state.pendingPhotos = [];
  await page.click('#standby-gallery');
  const tiles = page.locator('#gallery-grid button');
  await tiles.first().waitFor();
  assert.equal(await tiles.count(), 2);
  await tiles.first().click();
  assert(await page.isDisabled('#lb-download'));
  await page.click('#lb-next');
  const ready = () => page.waitForFunction(() => {
    const img = document.getElementById('lb-img');
    return img.complete && img.naturalWidth > 0;
  });
  await ready();
  assert.equal(await page.textContent('#lb-title'), 'GA411_2');
  const first = state.pendingPhotos;
  assert(first.length);
  state.pendingPhotos = null;
  for (const deliver of first) deliver();
  await page.waitForFunction(() => [...document.querySelectorAll('#gallery-grid img')].every((i) => i.naturalWidth));
  const pixels = (selector) => page.locator(selector).evaluate(async (img) => {
    await img.decode();
    const canvas = document.createElement('canvas');
    canvas.width = 4;
    canvas.height = 8;
    const ctx = canvas.getContext('2d');
    ctx.drawImage(img, 0, 0, 4, 8);
    return [...ctx.getImageData(0, 0, 4, 8).data];
  });
  const a = await pixels('#gallery-grid img[alt="GA811_1"]');
  const b = await pixels('#gallery-grid img[alt="GA411_2"]');
  assert.notDeepEqual(a, b);
  assert.deepEqual(await pixels('#lb-img'), b, 'Late first photo replaced the selected image');
  const downloadEvent = page.waitForEvent('download');
  await page.click('#lb-download');
  const download = await downloadEvent;
  assert.equal(download.suggestedFilename(), 'iFruit_GA411_2.jpg');
  assert.deepEqual(fs.readFileSync(await download.path()), images[1]);
  await page.click('#lb-prev');
  await ready();
  assert.deepEqual(await pixels('#lb-img'), a);
  for (const [width, height] of [[320, 568], [740, 320]]) {
    await page.setViewportSize({ width, height });
    assert(await page.evaluate(() => [...document.querySelectorAll('#lightbox button')].every((button) => {
      const r = button.getBoundingClientRect();
      return r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight;
    })), 'Viewer controls clipped at ' + width);
  }
  await page.setViewportSize({ width: 360, height: 760 });
  assert.equal(state.photoRequests, 2);
  await page.keyboard.press('ArrowRight');
  await ready();
  assert.deepEqual(await pixels('#lb-img'), b);
  await page.keyboard.press('Escape');
  await page.locator('#lightbox').waitFor({ state: 'hidden' });
  await page.keyboard.press('Escape');
  await page.locator('#gallery-bg').waitFor({ state: 'hidden' });
  assert.equal(await tiles.count(), 0);
}
async function check(engine) {
  const { game, state: s, wss } = fixture();
  const dir = fs.mkdtempSync(require('node:os').tmpdir() + '/ifruit-engines-');
  const config = dir + '/fixture.json';
  fs.writeFileSync(config, JSON.stringify(creds));
  game.listen(0, '127.0.0.1');
  await once(game, 'listening');
  const helper = spawn(
    base + '/dist/v1.0.0/ifruit-relay-linux-x86_64',
    [
      '--managed',
      '--config',
      config,
      '--address',
      '127.0.0.1',
      '--port',
      '0',
      '--desktop-port',
      '0',
      '--vodka-port',
      String(game.address().port),
      '--tls-mode',
      'http',
    ],
    { env: { ...process.env, IFRUIT_NO_BROWSER: '1', IFRUIT_ANDROID_PORT: '0' } },
  );
  let browser;
  try {
    const line = String((await once(helper.stderr, 'data', { signal: AbortSignal.timeout(10000) }))[0]);
    const host = line.match(/127\.0\.0\.1:\d+/g)?.[1];
    assert(host, 'No public loopback URL from relay');
    browser = await pw[engine].launch(
      engine === 'chromium' && process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {},
    );
    const page = await browser.newPage({ viewport: { width: 360, height: 760 } });
    const errors = [];
    page.on('pageerror', (e) => errors.push(e.message));
    page.setDefaultTimeout(10000);
    await page.goto('http://' + host + '/', { waitUntil: 'domcontentloaded' });
    await page.evaluate(() => {
      const img = document.querySelector('#screen');
      const ctx = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
      window.decoded = new Set();
      img.addEventListener('load', () => {
        ctx.drawImage(img, 0, 0, 1, 1);
        decoded.add(ctx.getImageData(0, 0, 1, 1).data.join(','));
      });
    });
    await page.fill('#in-token', creds.token);
    await page.fill('#in-pin', creds.pin);
    await page.click('#save-pairing');
    const drive = page.locator('#drive');
    await drive.waitFor();
    await checkGallery(page, s);
    assert.match(await drive.getAttribute('aria-label'), /53 kilometres per hour. Turn right. 99 m/);
    for (const [width, height] of [
      [320, 704],
      [412, 915],
      [852, 756],
      [740, 320],
    ]) {
      await page.setViewportSize({ width, height });
      assert(
        await page.evaluate(() =>
          ['drive', 'drive-route', 'drive-guide', 'drive-gauge', 'standby-actions'].every((id) => {
            const item = document.getElementById(id),
              r = item.getBoundingClientRect();
            return (
              r.left >= 0 &&
              r.right <= innerWidth &&
              r.top >= 0 &&
              r.bottom <= innerHeight &&
              r.height > 40 &&
              item.scrollWidth <= item.clientWidth + 1
            );
          }),
        ),
        engine + ' dashboard clipped at ' + width,
      );
    }
    await drive.press('Enter');
    assert.match(await drive.getAttribute('aria-label'), /33 miles per hour/);
    await page.setViewportSize({ width: 360, height: 760 });
    s.visible = true;
    const screen = page.locator('#screen');
    const moving = async () => {
      await screen.waitFor();
      await page.evaluate(() => decoded.clear());
      await page.waitForFunction(() => decoded.size >= 2);
    };
    await moving();
    assert.equal(s.open, 1);
    assert.equal(s.streams, 1);
    const times = [];
    for (const close of ['end', 'destroy']) {
      const start = Date.now();
      const stream = [...s.video].at(-1);
      stream[close]();
      await screen.waitFor({ state: 'hidden' });
      await moving();
      times.push(Date.now() - start);
    }
    assert.equal(s.streams, 3);
    s.still = true;
    s.quiet = true;
    await page.waitForTimeout(7500);
    assert(s.pings > 0 && s.polls >= 3);
    assert.equal(s.open, 1, 'a quiet socket that answers ping must stay connected');
    assert.equal(s.streams, 3, 'do not restart a static screen');
    s.muted = [...s.video].at(-1);
    s.still = false;
    await screen.waitFor({ state: 'hidden' });
    await moving();
    assert.equal(s.streams, 4);
    // Leave the first socket open but silent. Block further upgrades.
    s.httpOnly = true;
    s.visible = false;
    await drive.waitFor();
    assert.match(await drive.getAttribute('aria-label'), /33 miles per hour/);
    s.quiet = false;
    s.httpOnly = false;
    await page.waitForFunction(() => document.querySelector('#drive').clientWidth > 0);
    const until = Date.now() + 5000;
    while (s.open < 2 && Date.now() < until) await page.waitForTimeout(100);
    assert.equal(s.open, 2);
    s.visible = true;
    await moving();
    // Exercise the page lifecycle handlers without simulating a physical lock.
    async function hide() {
      await page.evaluate(() => window.dispatchEvent(new Event('pagehide')));
      const until = Date.now() + 3000;
      while ((s.video.size || wss.clients.size) && Date.now() < until) await page.waitForTimeout(50);
      assert.equal(s.video.size + wss.clients.size, 0);
      assert(!(await screen.isVisible()) && !(await drive.isVisible()));
    }
    const show = () => page.evaluate(() => window.dispatchEvent(new Event('pageshow')));
    await hide();
    const idle = s.frames;
    s.quiet = true;
    s.visible = false;
    s.turn = 'left';
    await page.waitForTimeout(1600);
    assert.equal(s.frames, idle);
    await show();
    await drive.waitFor();
    assert.match(await drive.getAttribute('aria-label'), /Turn left/);
    await hide();
    s.reject = true;
    await show();
    await page.locator('#setup').waitFor();
    assert.match(await page.locator('#setup-msg').innerText(), /rejected/i);
    assert.equal(await page.evaluate(() => !!localStorage.getItem('ifruit_t')), true);
    await hide();
    await show();
    await page.waitForTimeout(1800);
    assert.equal(s.denied, 1, 'rejected credentials should not loop');
    s.reject = s.quiet = false;
    await page.fill('#in-token', creds.token);
    await page.fill('#in-pin', creds.pin);
    await page.click('#save-pairing');
    await drive.waitFor();
    assert.match(await drive.getAttribute('aria-label'), /Turn left/);
    s.visible = true;
    await moving();
    assert.deepEqual(s.actions, []);
    assert.deepEqual(errors, []);
    console.log(engine, browser.version(), 'passed, clean end/reset to two new images (ms)', times);
  } finally {
    await browser?.close();
    helper.kill();
    for (const ws of wss.clients) ws.terminate();
    game.close();
    game.closeAllConnections();
    fs.rmSync(dir, { recursive: true });
  }
}
const engines = process.argv.slice(2);
Promise.all(
  (engines.length ? engines : ['chromium', 'firefox', 'webkit']).map((engine) =>
    check(engine).catch((e) => {
      console.error(engine, e);
      process.exitCode = 1;
    }),
  ),
);
