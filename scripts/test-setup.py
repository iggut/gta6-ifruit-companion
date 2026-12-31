"""Check QR pixels and same-tab setup in Chromium against a packaged Linux relay."""
import argparse
import base64
import hashlib
import json
import os
import re
import shutil
import socket
import ssl
import subprocess
import tempfile
import time
import threading
import urllib.error
import urllib.request
from contextlib import contextmanager
from http.client import HTTPSConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

ROOT = Path(__file__).resolve().parents[1]
RELEASE = ROOT / 'dist' / ('v' + (ROOT / 'VERSION').read_text().strip())
HTTP = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def port():
    with socket.socket() as probe:
        probe.bind(('127.0.0.1', 0))
        return str(probe.getsockname()[1])


def wait_for(predicate):
    deadline = time.monotonic() + 6
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(.1)
    raise AssertionError(f'Timed out at line {predicate.__code__.co_firstlineno}')


@contextmanager
def browser(folder):
    number = port()
    endpoint = 'http://127.0.0.1:' + number

    def request(path, body=None, method=None):
        req = urllib.request.Request(endpoint + path, method=method,
                                     data=None if body is None else json.dumps(body).encode(),
                                     headers={'Content-Type': 'application/json'})
        with HTTP.open(req, timeout=12) as response:
            return json.load(response)['value']

    def ready():
        try:
            return request('/status')['ready']
        except urllib.error.URLError:
            return False

    args = ['--headless', '--user-data-dir=' + str(folder / 'profile'), '--window-size=1360,970',
            '--disable-background-networking', '--no-first-run', '--disable-sync', '--disable-extensions']
    options = {'binary': shutil.which('chromium'), 'args': args}
    with subprocess.Popen(['chromedriver', '--port=' + number], stdout=subprocess.DEVNULL) as driver:
        try:
            wait_for(ready)
            session = request('/session', {'capabilities': {'alwaysMatch': {'goog:chromeOptions': options}}})
            endpoint += '/session/' + session['sessionId']
            try:
                yield request
            finally:
                request('', method='DELETE')
        finally:
            driver.terminate()


def check_expired_code(android, params):
    # Use the fingerprint in the original QR before sending the test ticket.
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    context.check_hostname = False
    context.verify_mode = ssl.CERT_NONE
    conn = HTTPSConnection('127.0.0.1', int(android), timeout=4, context=context)
    try:
        conn.connect()
        digest = hashlib.sha256(conn.sock.getpeercert(binary_form=True)).hexdigest()
        if params['cert'] != [digest]:
            raise AssertionError('Android relay certificate differs from QR')
        conn.request('POST', '/pair', b'', {'Authorization': 'Pair ' + params['code'][0]})
        assert conn.getresponse().status == 403
    finally:
        conn.close()


def check(request, local, public, android, blocked, expiry):
    def element(key):
        found = request('/element', {'using': 'css selector', 'value': '#' + key})
        return '/element/' + next(iter(found.values()))

    def evaluate(condition):
        return request('/execute/sync', {'script': 'return ' + condition, 'args': []})

    def visit(url):
        request('/url', {'url': url})
        assert evaluate('document.documentElement.scrollWidth <= innerWidth')

    def qr(label):
        wait_for(lambda: evaluate('qr.complete && qr.naturalWidth && !qr.hidden && qr.alt === ' + json.dumps(label)))
        image = base64.b64decode(request(element('qr') + '/screenshot'))
        return subprocess.check_output(['zbarimg', '-q', '--raw', '-'], input=image).decode().strip()

    def state():
        with HTTP.open(local + '/state', timeout=3) as response:
            return json.load(response)

    def activate(tabs=0):
        keys = [{'type': action, 'value': key} for key in ('\ue004',) * tabs + ('\ue007',)
                for action in ('keyDown', 'keyUp')]
        request('/actions', {'actions': [{'type': 'key', 'id': 'keyboard', 'actions': keys}]})

    def link_cleared():
        return evaluate('qr.hidden && !document.querySelector("#pair-url").value && '
                        'document.querySelector("#pair-link").hidden')

    visit(local + '/')
    assert evaluate('document.querySelector("#secure").disabled') == blocked
    install = qr('Android download page')
    assert install == public + '/setup' and state()['seconds'] == 0
    if not blocked:
        # Reach encrypted pairing with Tab, Tab, Enter.
        activate(tabs=2)
        assert evaluate('document.activeElement.id') == 'secure'
        secure = urlsplit(qr('One-time encrypted Android pairing'))
        params = parse_qs(secure.query)
        assert (secure.scheme, secure.netloc) == ('ifruit', 'pair')
        assert params['host'] == ['https://127.0.0.1:' + android] and len(params['cert'][0]) == 64
        assert evaluate('!document.querySelector("#pair-url").value')
        activate(tabs=2)
        wait_for(lambda: evaluate('document.activeElement.id === "pair-url"'))
        assert evaluate('document.activeElement.value') == secure.geturl()
        assert evaluate('document.activeElement.selectionEnd === document.activeElement.value.length')
        request(element('copy-link') + '/click', {})
        wait_for(lambda: evaluate('document.querySelector("#link-result").textContent.startsWith("Copied.")'))
        assert evaluate('document.documentElement.scrollWidth <= innerWidth')
        request('/goog/cdp/execute', {'cmd': 'Emulation.setDeviceMetricsOverride',
                                      'params': dict(width=320, height=704, deviceScaleFactor=1, mobile=True)})
        assert evaluate('innerWidth === 320 && document.documentElement.scrollWidth <= innerWidth')
        for key in ('reveal', 'copy-link'):
            assert request(element(key) + '/rect')['height'] >= 44
        request('/goog/cdp/execute', {'cmd': 'Emulation.clearDeviceMetricsOverride', 'params': {}})
        # Another desktop tab reissues while the private link is expanded.
        other = urllib.request.Request(local + '/secure-qr', data=b'', headers={
            'Origin': local, 'X-iFruit-Setup': '1'})
        with HTTP.open(other, timeout=3) as response:
            assert response.status == 200
        wait_for(link_cleared)
        assert evaluate('document.querySelector("#status").textContent.includes("replaced")')
        assert evaluate('document.activeElement.id') == 'secure', 'Focus lost after replacement'
        check_expired_code(android, params)
        activate()
        renewed = parse_qs(urlsplit(qr('One-time encrypted Android pairing')).query)
        assert renewed['code'] != params['code']
        print('Keyboard reveal matched QR, copy succeeded and replacement cleared both')
    request(element('new') + '/click', {})
    link = qr('One-time browser pairing')
    assert link.startswith(install + '#') and len(urlsplit(link).fragment) == 32
    if expiry and not blocked:
        request(element('secure') + '/click', {})
        previous = parse_qs(urlsplit(qr('One-time encrypted Android pairing')).query)
        request(element('reveal') + '/click', {})
        wait_for(lambda: evaluate('!!document.querySelector("#pair-url").value'))
        time.sleep(61)
        wait_for(link_cleared)
        wait_for(lambda: evaluate('qr.hidden && document.querySelector("#status").textContent.includes("expired")'))
        assert evaluate('document.activeElement.id') == 'secure', 'Focus lost after expiry'
        check_expired_code(android, previous)
        activate()
        fresh = parse_qs(urlsplit(qr('One-time encrypted Android pairing')).query)
        assert previous['code'] != fresh['code']
        print('Expired Android code hidden, refused and replaced')
    request(element('install') + '/click', {})
    assert qr('Android download page') == install

    # Navigating between these links changes just the fragment. No reload.
    request('/goog/cdp/execute', {'cmd': 'Emulation.setDeviceMetricsOverride',
                                  'params': dict(width=320, height=704, deviceScaleFactor=1, mobile=True)})
    for url in (install, link, install, link):
        visit(url)
        wait_for(lambda: request(element('actions') + '/displayed') == (url == link))
        assert not request(element('open') + '/displayed')
        assert evaluate('document.documentElement.scrollWidth <= innerWidth')
    with HTTP.open(public + '/iFruitCompanion.apk', timeout=5) as response:
        assert response.read() == (RELEASE / 'iFruitCompanion.apk').read_bytes()
    assert not state()['paired']
    request(element('web') + '/click', {})
    wait_for(lambda: state()['paired'] and evaluate("""(
        location.pathname === '/' && localStorage.getItem('ifruit_t') &&
        localStorage.getItem('ifruit_t') !== 'fixture-0123456789' &&
        /^[a-f0-9]{6}$/.test(localStorage.getItem('ifruit_device_ref')) &&
        document.getElementById('device-reference')?.textContent.endsWith(localStorage.getItem('ifruit_device_ref'))
    )"""))


class DrivingGame(BaseHTTPRequestHandler):
    def do_GET(self):
        # The relay translates the browser's WebSocket query to game headers.
        # Decline upgrades until polling is tested.
        url = urlsplit(self.path)
        if (self.server.allow_ws and url.path == '/api/ws'
                and self.headers.get('Upgrade', '').lower() == 'websocket'
                and not url.query and self.headers.get('Authorization') == 'Bearer fixture-0123456789:0123'):
            self.dashboard_socket()
            return
        if self.path != '/api/status' or self.headers.get('Authorization') != 'Bearer fixture-0123456789:0123':
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.end_headers()
        self.wfile.write(json.dumps({'game_hooked':True, 'drive':self.server.reading}).encode())

    def dashboard_socket(self):
        key = self.headers['Sec-WebSocket-Key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11'
        self.protocol_version = 'HTTP/1.1'
        self.send_response(101)
        self.send_header('Upgrade', 'websocket')
        self.send_header('Connection', 'Upgrade')
        self.send_header('Sec-WebSocket-Accept', base64.b64encode(hashlib.sha1(key.encode()).digest()).decode())
        self.end_headers()
        self.close_connection = True
        self.server.sockets.append(self.connection)
        # Only short, masked JSON pings are expected from browser standby.
        try:
            while True:
                header = self.rfile.read(2)
                if len(header) < 2 or header[0] == 0x88:
                    return
                size = header[1] & 127
                if header[0] != 0x81 or not header[1] & 128 or size >= 126:
                    self.server.actions.append('unexpected WebSocket frame')
                    return
                mask, data = self.rfile.read(4), self.rfile.read(size)
                if len(mask) != 4 or len(data) != size:
                    return
                message = json.loads(bytes(v ^ mask[i % 4] for i, v in enumerate(data)))
                if message == {'t': 'ping'}:
                    self.server.pings.append(self.connection)
                else:
                    self.server.actions.append('unexpected WebSocket command')
        except OSError:
            pass

    def do_POST(self):
        self.server.actions.append(self.path)
        self.send_error(404)

    def log_message(self, *args):
        pass


@contextmanager
def driving_game():
    with ThreadingHTTPServer(('127.0.0.1', 0), DrivingGame) as server:
        server.reading = None
        server.allow_ws = False
        server.sockets, server.pings = [], []
        server.actions = []
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()


def check_dashboard(request, game):
    def evaluate(expr):
        return request('/execute/sync', {'script': 'return ' + expr, 'args': []})

    def click(key):
        obj = request('/element', {'using': 'css selector', 'value': '#' + key})
        request('/element/' + next(iter(obj.values())) + '/click', {})

    def label():
        return evaluate('document.getElementById("drive").getAttribute("aria-label")') or ''

    # First matching vehicle samples from the two live drive-26 traces.
    car = dict(vehicle=True, remaining_ms=2947, vehicle_mps=14.80684, distance=138.25,
               bearing=31, road_m=415.343, turn='right', turn_m=98.873)
    game.reading = car
    wait_for(lambda: '53 kilometres per hour. Turn right. 99 m. 415 m remaining' in label())
    for width, height in [(320, 704), (412, 915), (852, 756), (740, 320)]:
        request('/goog/cdp/execute', {'cmd': 'Emulation.setDeviceMetricsOverride',
                                      'params': dict(width=width, height=height, deviceScaleFactor=1, mobile=True)})
        assert evaluate('innerWidth') == width
        assert evaluate('document.getElementById("standby").scrollHeight <= innerHeight')
        assert evaluate("""['drive','drive-route','drive-guide','drive-gauge','standby-actions'].every(id=>{
            const item=document.getElementById(id), r=item.getBoundingClientRect();
            return r.left>=0 && r.right<=innerWidth && r.top>=0 && r.bottom<=innerHeight &&
                r.height>40 && item.scrollWidth<=item.clientWidth+1;
        })"""), width
        if width >= 800:
            assert evaluate('document.getElementById("drive-gauge").getBoundingClientRect().right < innerWidth/2')
            assert evaluate('document.getElementById("drive-route").getBoundingClientRect().left > innerWidth/2')
    evaluate('document.getElementById("drive").focus()')
    keys = [{'type': action, 'value': '\ue007'} for action in ('keyDown', 'keyUp')]
    request('/actions', {'actions': [{'type': 'key', 'id': 'keyboard', 'actions': keys}]})
    assert '33 miles per hour. Turn right. 324 ft. 0.26 mi remaining' in label()
    request('/refresh', {})
    wait_for(lambda: '33 miles per hour' in label())
    game.reading = dict(vehicle=True, remaining_ms=2963, vehicle_mps=0, distance=630.23,
                        bearing=-102.79, road_m=943.596, turn='u_turn', turn_m=824.377)
    wait_for(lambda: 'U-turn. 0.51 mi. 0.59 mi remaining' in label())
    click('standby-setup')
    click('drive-enabled')
    assert not label()
    request('/refresh', {})
    assert not evaluate('document.getElementById("drive-enabled").checked')
    click('standby-setup')
    click('drive-enabled')
    click('save-pairing')
    wait_for(lambda: 'U-turn' in label())
    game.reading = None
    wait_for(lambda: not label())
    assert not any(path.startswith('/api/unlock') for path in game.actions)
    print('Packaged browser dashboard, HTTP fallback, layouts, keyboard, unit preference, opt-out and exit passed')


def check_dashboard_gap(request, game):
    def send(**msg):
        data = json.dumps(msg).encode()
        length = bytes([len(data)]) if len(data) < 126 else b'\x7e' + len(data).to_bytes(2, 'big')
        game.sockets[-1].sendall(b'\x81' + length + data)

    def label():
        return request('/execute/sync', {'script': 'return document.getElementById("drive").ariaLabel',
                                         'args': []}) or ''

    game.reading = None
    request('/refresh', {})
    game.allow_ws = True
    wait_for(lambda: game.sockets)
    first = game.sockets[0]
    car = dict(vehicle=True, remaining_ms=1200, vehicle_mps=0, distance=220,
               bearing=31, road_m=245, turn='right', turn_m=90)
    send(t='status', game_hooked=True, drive=car)
    wait_for(lambda: 'Turn right. 295 ft' in label())
    wait_for(lambda: not label())
    # Deliver an entire old message after expiry, ahead of the pong.
    send(t='status', game_hooked=True, drive=car)
    time.sleep(.3)
    assert not label(), 'queued direction became visible again'
    assert game.pings == [first]
    send(t='pong')
    send(t='status', game_hooked=True, drive=dict(car, turn='left'))
    wait_for(lambda: 'Turn left. 295 ft' in label())
    assert len(game.sockets) == 1
    wait_for(lambda: game.pings == [first, first])
    # Withhold this reply while the old connection delivers more messages.
    for _ in range(4):
        send(t='status', game_hooked=True, drive=car)
        time.sleep(.35)
        assert not label()
    wait_for(lambda: len(game.sockets) == 2)
    send(t='status', game_hooked=True, drive=dict(car, distance=25, road_m=28))
    wait_for(lambda: 'At waypoint' in label())
    send(t='status', game_hooked=True, drive={'vehicle': False})
    wait_for(lambda: not label())
    assert not game.actions, game.actions
    print('Packaged browser rejected queued turns, recovered on a new socket and reached the waypoint')


def check_device_removal(request, local, public):
    def js(expr):
        return request('/execute/sync', {'script': 'return ' + expr, 'args': []})

    def click(selector):
        obj = request('/element', {'using': 'css selector', 'value': selector})
        request('/element/' + next(iter(obj.values())) + '/click', {})

    ref = js("localStorage.getItem('ifruit_device_ref')")
    request('/url', {'url': local + '/'})
    click('#devices-panel summary')
    wait_for(lambda: js('document.querySelectorAll("#device-list li").length === 1'))
    assert ref in js('document.querySelector("#device-list").textContent')
    click('#device-list .rename')
    request('/alert/text', {'text': 'Desk browser'})
    request('/alert/accept', {})
    wait_for(lambda: js('document.getElementById("device-result").textContent') == 'Device renamed.')
    for action in ('dismiss', 'accept'):
        click('#device-list .revoke')
        assert 'Desk browser · ' + ref in request('/alert/text')
        request('/alert/' + action, {})
    wait_for(lambda: js('document.getElementById("device-result").textContent') == 'Pairing revoked.')
    assert js('document.querySelectorAll("#device-list li").length === 0')
    request('/url', {'url': public + '/'})
    wait_for(lambda: js('document.getElementById("setup-msg").textContent.includes("rejected")'))
    print('Device reference, rename, canceled revoke, confirmed revoke and denied reconnect passed')


def check_gps_map(request, local):
    """Exercise the picker with a synthetic canvas only. Never capture a real display."""
    def js(script):
        return request('/execute/sync', {'script': script, 'args': []})

    def click(key):
        obj = request('/element', {'using': 'css selector', 'value': '#gps-' + key})
        request('/element/' + next(iter(obj.values())) + '/click', {})

    def preview():
        return js('return !document.querySelector("#gps-editor").hidden && !document.querySelector("#gps-controls").disabled')

    request('/url', {'url': local + '/'})
    assert js('return !!document.querySelector("#gps-map summary")'), 'Missing GPS map setup'
    js("""
        document.querySelector('#gps-map').open = true;
        const source = document.createElement('canvas');
        source.width = 1400; source.height = 1000;
        const ctx = source.getContext('2d');
        ctx.fillStyle = 'red'; ctx.fillRect(0, 0, 1400, 1000);
        ctx.fillStyle = 'lime'; ctx.fillRect(320, 120, 760, 760);
        window.shot = source;
        const fetch = window.fetch;
        window.sent = [];
        window.fetch = (url, options) => {
            if (url.startsWith('/gps-map')) sent.push([url, options.method, options.body?.type]);
            return fetch(url, options);
        };
        navigator.mediaDevices.getDisplayMedia = options => {
            if (options.audio !== false) throw Error('Requested audio');
            const stream = source.captureStream(5);
            window.track = stream.getVideoTracks()[0];
            const frames = setInterval(() => {
                if (track.readyState === 'ended') clearInterval(frames);
                else ctx.fillRect(0, 0, 2, 2);
            }, 50);
            return Promise.resolve(stream);
        };
    """)
    click('capture')
    wait_for(preview)
    assert js('return track.readyState') == 'ended'
    assert js("""
        const view = document.querySelector('#gps-preview');
        return [view.width, view.height, ...view.getContext('2d').getImageData(1, 1, 1, 1).data];
    """) == [760, 760, 0, 255, 0, 255]
    js("""
        const x = document.querySelector('#gps-x');
        x.value = x.min; x.dispatchEvent(new Event('input'));
    """)
    assert js('return document.querySelector("#gps-preview").getContext("2d").getImageData(1,1,1,1).data[0]') == 255
    click('discard')
    assert not preview() and js('return sent') == []
    js("""
        shot.toBlob(blob => {
            const transfer = new DataTransfer();
            transfer.items.add(new File([blob], 'test.png', {type:'image/png'}));
            const input = document.querySelector('#gps-file');
            input.files = transfer.files;
            input.dispatchEvent(new Event('change'));
        }, 'image/png');
    """)
    wait_for(preview)
    assert js('return sent') == []
    click('approve')
    wait_for(lambda: js('return document.querySelector("#gps-result").classList.contains("success")'))
    assert not preview()
    assert js('return sent') == [['/gps-map', 'POST', 'image/jpeg']]
    click('clear')
    wait_for(lambda: js('return document.querySelector("#gps-result").textContent.includes("Cleared")'))
    assert js('return sent[1].slice(0,2)') == ['/gps-map/clear', 'POST']
    print('GPS still, stopped tracks, adjustable preview, discard, file selection, approval and clear passed')


def run(blocked, expiry):
    with tempfile.TemporaryDirectory() as temporary, driving_game() as game:
        folder = Path(temporary)
        config = folder / 'fixture.json'
        config.write_text('{"token":"fixture-0123456789","pin":"0123"}')
        web = port()
        android = web if blocked else port()
        command = [RELEASE / 'ifruit-relay-linux-x86_64', '--managed', '--address', '127.0.0.1',
                   '--config', config, '--desktop-port', '0', '--port', web, '--vodka-port', str(game.server_port),
                   '--tls-mode', 'http']
        env = dict(os.environ, IFRUIT_NO_BROWSER='1', IFRUIT_ANDROID_PORT=android)
        with subprocess.Popen(command, stdin=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env) as relay:
            try:
                local, public = re.findall(r'127[.]0[.]0[.]1:[0-9]+', relay.stderr.readline())
                with browser(folder) as request:
                    check(request, 'http://' + local, 'http://' + public, android, blocked, expiry)
                    if not blocked:
                        check_dashboard(request, game)
                        check_dashboard_gap(request, game)
                    check_device_removal(request, 'http://' + local, 'http://' + public)
                    if not blocked:
                        check_gps_map(request, 'http://' + local)
            finally:
                relay.terminate()
    print('Chromium setup passed with Android', 'unavailable' if blocked else 'available')


def check_web_port(request, local, initial, replacement, busy):
    """Change the managed port with a real confirmation dialog and read back the QR pixels."""
    def element(key):
        obj = request('/element', {'using': 'css selector', 'value': '#' + key})
        return '/element/' + next(iter(obj.values()))

    def js(expr):
        return request('/execute/sync', {'script': 'return ' + expr, 'args': []})

    def code():
        wait_for(lambda: js('qr.complete && qr.naturalWidth && !qr.hidden'))
        image = base64.b64decode(request(element('qr') + '/screenshot'))
        return subprocess.check_output(['zbarimg', '-q', '--raw', '-'], input=image, stderr=subprocess.DEVNULL).decode().strip()

    def edit(number, accept=True):
        field = element('web-port')
        request(field + '/clear', {})
        request(field + '/value', {'text': str(number)})
        request(element('web-apply') + '/click', {})
        assert str(number) in request('/alert/text')
        request('/alert/' + ('accept' if accept else 'dismiss'), {})

    request('/url', {'url': local + '/'})
    assert code() == initial + '/setup'
    js('document.querySelector("#web-options").open=true')
    request('/goog/cdp/execute', {'cmd': 'Emulation.setDeviceMetricsOverride',
                                  'params': dict(width=320, height=704, deviceScaleFactor=1, mobile=True)})
    assert js('innerWidth === 320 && document.documentElement.scrollWidth <= innerWidth')
    for key in ('web-port', 'web-apply', 'web-reset'):
        assert request(element(key) + '/rect')['height'] >= 44
    request('/goog/cdp/execute', {'cmd': 'Emulation.clearDeviceMetricsOverride', 'params': {}})
    request(element('new') + '/click', {})
    wait_for(lambda: js('qr.alt === "One-time browser pairing" && !qr.hidden'))
    prior = code()
    assert prior.startswith(initial + '/setup#')
    android = js('document.querySelector("#android-address").textContent')
    edit(replacement, False)
    assert code() == prior
    edit(busy)
    wait_for(lambda: js('document.querySelector("#web-result").textContent.includes("unavailable")'))
    assert code() == prior
    edit(replacement)
    wait_for(lambda: js('document.querySelector("#web-result").className === "success"'))
    changed = code()
    target = initial.rsplit(':', 1)[0] + ':' + str(replacement)
    assert changed.startswith(target + '/setup#') and urlsplit(prior).fragment != urlsplit(changed).fragment
    assert js('document.querySelector("#android-address").textContent') == android
    assert js('document.querySelector("#web-address").textContent') == urlsplit(target).netloc
    request(element('install') + '/click', {})
    wait_for(lambda: js('qr.alt === "Android download page" && !qr.hidden'))
    assert code() == target + '/setup'
    with HTTP.open(target + '/iFruitCompanion.apk', timeout=5) as resp:
        assert resp.read() == (RELEASE / 'iFruitCompanion.apk').read_bytes()
    print('Browser port edit passed, including cancellation, conflict, new QR and download')


def managed_web():
    with tempfile.TemporaryDirectory() as tmp, socket.socket() as busy:
        busy.bind(('127.0.0.1', 0))
        busy.listen()
        folder = Path(tmp)
        config = folder / 'fixture.json'
        config.write_text('{"token":"fixture-0123456789","pin":"0123"}')
        setting = Path(str(config) + '.web-port')
        setting.write_text(port())
        command = [RELEASE / 'ifruit-relay-linux-x86_64', '--managed', '--address', '127.0.0.1',
                   '--config', config, '--desktop-port', '0', '--vodka-port', '0', '--tls-mode', 'http']
        env = dict(os.environ, IFRUIT_NO_BROWSER='1', IFRUIT_ANDROID_PORT=port())
        for attempt in range(2):
            with subprocess.Popen(command, stdin=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env) as relay:
                try:
                    local, public = re.findall(r'127[.]0[.]0[.]1:[0-9]+', relay.stderr.readline())
                    assert public == '127.0.0.1:' + setting.read_text().strip()
                    if attempt == 0:
                        replacement = port()
                        with browser(folder) as request:
                            check_web_port(request, 'http://' + local, 'http://' + public,
                                           replacement, busy.getsockname()[1])
                        assert setting.read_text().strip() == replacement
                    else:
                        with HTTP.open('http://' + public + '/setup', timeout=4) as response:
                            assert response.status == 200
                finally:
                    relay.terminate()
    print('Browser port persisted on managed restart')


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Enable Python assertions to run this test.')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--expiry', action='store_true', help='wait for real Android code expiry')
    args = parser.parse_args()
    managed_web()
    for unavailable in (False, True):
        run(unavailable, args.expiry)
