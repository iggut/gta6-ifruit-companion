"""Exercise the Linux helper's first-run and ownership contract without opening a browser."""
import argparse
import base64
import hashlib
import json
import os
import re
import socket
import ssl
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.request
from contextlib import ExitStack, contextmanager
from http.client import HTTPConnection, HTTPSConnection
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from check_devices import check_devices, revoke, verify_status

ROOT = Path(__file__).resolve().parents[1]
NATIVE = ROOT / 'pengvin/ifruit-companion/native'


class Game(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == '/api/ws' and self.headers.get('Authorization') == 'Bearer fixture-0123456789:0123':
            # The fixture only supports a single short masked WebSocket ping.
            key = self.headers['Sec-WebSocket-Key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11'
            self.send_response(101)
            self.send_header('Upgrade', 'websocket')
            self.send_header('Connection', 'Upgrade')
            self.send_header('Sec-WebSocket-Accept', base64.b64encode(hashlib.sha1(key.encode()).digest()).decode())
            self.end_headers()
            self.wfile.write(b'\x81\x0e{"t":"status"}')
            if self.rfile.read(2) == b'\x89\x88':
                mask = self.rfile.read(4)
                data = self.rfile.read(8)
                self.wfile.write(b'\x8a\x08' + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))
            return
        if self.path == '/stream' and self.headers.get('Authorization') == 'Bearer fixture-0123456789:0123':
            self.send_response(200)
            self.send_header('X-iFruit-Framing', 'jpeg-v1')
            self.end_headers()
            if self.server.capture:
                start, done, images = self.server.capture
                for i, image in enumerate(images):
                    if i == 1 and not start.wait(6):
                        return
                    self.wfile.write(b'--frame\r\nContent-Type: image/jpeg\r\nContent-Length: '
                                     + str(len(image)).encode() + b'\r\n\r\n' + image + b'\r\n')
                done.wait(6)
                return
            # Exact native multipart framing. No image decoder is involved.
            for stamp in range(1, 4501):
                image = (b'\xff\xd8\xff\xef\x00\x10IFRT1:00000031\xff\xef\x00\x14IFTS1:'
                         + f'{stamp:012X}'.encode() + b'\xff\xd9')
                if self.server.slow_reader and stamp <= 32:
                    # Let enough complete pictures through to fill the TCP
                    # window while the HTTPS reader is deliberately paused.
                    time.sleep(.010)
                    image = image[:-2] + b'\xff' * (48 << 10) + image[-2:]
                self.wfile.write(b'--frame\r\nContent-Type: image/jpeg\r\nContent-Length: '
                                 + str(len(image)).encode() + b'\r\n\r\n' + image + b'\r\n')
            return
        if self.path != '/api/status' or self.headers.get('Authorization') != 'Bearer fixture-0123456789:0123':
            self.send_error(401)
            return
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{}')

    def do_POST(self):
        if self.headers.get('Authorization') != 'Bearer fixture-0123456789:0123':
            self.send_error(401)
            return
        if self.path in ('/internal/android/start', '/internal/android/frame',
                         '/internal/android/avc', '/internal/android/stop'):
            if self.path.endswith('/avc'):
                if self.headers.get('Content-Length') != '5':
                    self.send_error(400)
                    return
                if self.rfile.read(5)[4] == 1:
                    time.sleep(.320)
            self.send_response(204)
            if self.path.endswith('/start'):
                self.send_header('X-iFruit-AVC', '1')
            self.end_headers()
            return
        if self.path != '/api/unpair':
            self.send_error(401)
            return
        self.send_response(200)
        self.end_headers()
        self.wfile.write(self.server.unpair_reply)

    def log_message(self, *args):
        pass


def check_delivery(mobile, digest, credentials):
    """Pass disposable loopback credentials over stdin. Never log them."""
    src = ROOT / 'android/src/com/gta6/ifruit'
    with tempfile.TemporaryDirectory() as classes:
        sources = ['HttpWire', 'ShareWire', 'ShareDatagram', 'ShareTransport', 'ShareStats']
        subprocess.run(['javac', '--release', '11', '-d', classes,
                        *(src / (name + '.java') for name in sources),
                        ROOT / 'android/tests/transport/DeliveryTest.java'], check=True)
        auth = credentials['token'] + ':' + credentials['pin']
        subprocess.run(['java', '-Djava.net.preferIPv4Stack=true', '-cp', classes,
                        'com.gta6.ifruit.DeliveryTest', str(mobile)],
                       input=f'{digest}\n{auth}\n', text=True, check=True, timeout=15)


def check_copy_resume(game, mobile, digest, ctx, credentials):
    """Disconnect inside a picture, then compare the entire suffix byte for byte."""
    headers = {'Authorization': 'Bearer ' + credentials['token'] + ':' + credentials['pin'],
               'X-iFruit-Viewer': 'a' * 32, 'X-iFruit-Clip': 'b' * 32, 'X-iFruit-Route': '00000031'}
    resume = 'X-iFruit-Clip-Resume'

    @contextmanager
    def request(action, extra, expected=200):
        conn = HTTPSConnection('127.0.0.1', mobile, context=ctx, timeout=5)
        try:
            conn.connect()
            assert hashlib.sha256(conn.sock.getpeercert(binary_form=True)).hexdigest() == digest
            if action == 'stream':
                conn.request('GET', '/stream', headers={**headers, **extra})
            else:
                conn.request('POST', '/api/clip/' + action, b'', {**headers, **extra})
            with conn.getresponse() as reply:
                assert reply.status == expected, (action, reply.status)
                yield reply
        finally:
            conn.close()

    def picture(i):
        return (b'\xff\xd8\xff\xef\x00\x10IFRT1:00000031\xff\xef\x00\x14IFTS1:'
                + f'{i * 40000:012X}'.encode() + b'\xff\xda' + bytes([i]) * 8192 + b'\xff\xd9')

    def packet(i):
        data = picture(i)
        return len(data).to_bytes(4, 'big') + data

    def read_picture(reply):
        assert reply.readline() == b'--frame\r\n'
        assert reply.readline() == b'Content-Type: image/jpeg\r\n'
        length = int(reply.readline().split(b':')[1])
        assert reply.readline() == b'\r\n'
        data = reply.read(length)
        assert reply.read(2) == b'\r\n'
        return data

    start, done = threading.Event(), threading.Event()
    game.capture = start, done, [picture(i) for i in range(49)]
    try:
        with request('stream', {'X-iFruit-Camera-Timing': '1', 'Connection': 'close',
                                'Accept': 'multipart/x-mixed-replace'}) as stream:
            assert read_picture(stream) == picture(0)
            with request('start', {}, 204):
                start.set()
            for _ in range(48):
                if read_picture(stream) == picture(48):
                    break
            else:
                raise AssertionError('Last timed picture did not arrive')
            with request('finish', {resume: 'ready', 'X-iFruit-First': '40000',
                                    'X-iFruit-Last': str(48 * 40000)}) as first:
                assert first.getheader(resume) == 'ready'
                assert int.from_bytes(first.read(4), 'big') == 48
                prefix = b''.join(packet(i) for i in range(1, 8)) + packet(8)[:1000]
                assert first.read(len(prefix)) == prefix
            with request('finish', {resume: '7'}) as second:
                assert second.getheader(resume) == '7'
                assert int.from_bytes(second.read(4), 'big') == 41
                assert second.read() == b''.join(packet(i) for i in range(8, 49))
            with request('finish', {resume: '8'}, 409):
                pass
    finally:
        start.set()
        done.set()
        game.capture = None
    print('Packaged Linux relay resumed from picture eight and released the transfer')


def check_packaged_pairing(opener, desktop, port, mobile, apk, slow_reader=False, chunked=False, game=None):
    """Exercise the actual QR pixels and bundled APK on disposable loopback listeners."""
    def issue(path):
        req = urllib.request.Request(desktop + path, data=b'', headers={
            'Origin': desktop.rstrip('/'), 'X-iFruit-Setup': '1'})
        with opener.open(req, timeout=4) as response:
            png = response.read()
        data = subprocess.check_output(['zbarimg', '-q', '--raw', '-'], input=png, stderr=subprocess.DEVNULL)
        return urlsplit(data.decode().strip())

    def state(android):
        with opener.open(desktop + ('state?android=1' if android else 'state'), timeout=4) as response:
            return json.load(response)

    # A reissue cancels the older ticket of that type. Generating a
    # secure code must leave the current web ticket available.
    download = f'http://127.0.0.1:{port}/setup'
    assert issue('install-qr').geturl() == download
    assert state(False)['seconds'] == 0
    old_web = issue('qr').fragment
    old_secure = parse_qs(issue('secure-qr').query, strict_parsing=True)['code'][0]
    web = issue('qr')
    assert web.geturl().split('#')[0] == download and web.fragment
    for base in (desktop, f'http://127.0.0.1:{port}/'):
        with opener.open(base + 'iFruitCompanion.apk', timeout=5) as response:
            assert response.getheader('Content-Disposition') == 'attachment; filename="iFruitCompanion.apk"'
            assert response.read() == apk.read_bytes()
    secure = issue('secure-qr')
    assert issue('install-qr').geturl() == download
    assert (secure.scheme, secure.netloc) == ('ifruit', 'pair')
    query = parse_qs(secure.query, strict_parsing=True)
    assert query['host'] == [f'https://127.0.0.1:{mobile}']
    assert 290 < state(False)['seconds'] <= 300
    assert 50 < state(True)['seconds'] <= 60
    assert not state(False)['paired'] and not state(True)['paired']

    # The Android app pins the self-signed certificate in the QR. Check
    # that fingerprint on each connection before sending the test code.
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE
    for android, prior, current in ((True, old_secure, query['code'][0]),
                                    (False, old_web, web.fragment)):
        assert prior and current and prior != current
        assert not state(android)['paired']
        for code, expected in ((prior, 403), (current, 200), (current, 403)):
            conn = (HTTPSConnection('127.0.0.1', mobile, timeout=4, context=ctx) if android
                    else HTTPConnection('127.0.0.1', int(port), timeout=4))
            try:
                if android:
                    conn.connect()
                    digest = hashlib.sha256(conn.sock.getpeercert(binary_form=True)).hexdigest()
                    if query['cert'] != [digest]:
                        raise AssertionError('Android relay certificate differs from QR')
                conn.request('POST', '/pair', b'', {'Authorization': 'Pair ' + code})
                response = conn.getresponse()
                assert response.status == expected, (android, response.status)
                body = response.read()
                if android and expected == 200:
                    credentials = json.loads(body)
            finally:
                conn.close()
        assert state(android)['paired']
    # The fixture is a burst, so scheduling can choose different pictures on
    # each run. Every input must still have exactly one decision in the report.
    conn = HTTPSConnection('127.0.0.1', mobile, context=ctx, timeout=5)
    try:
        conn.connect()
        if hashlib.sha256(conn.sock.getpeercert(binary_form=True)).hexdigest() != query['cert'][0]:
            raise AssertionError('Unexpected stream certificate')
        if slow_reader:
            conn.sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 64 << 10)
        conn.request('GET', '/stream', headers={
            'Authorization': 'Bearer ' + credentials['token'] + ':' + credentials['pin'],
            'Accept': 'multipart/x-mixed-replace', 'Connection': 'close',
            'X-iFruit-Camera-Timing': '1'})
        reply = conn.getresponse()
        assert reply.chunked == chunked
        assert reply.getheader('Transfer-Encoding') == ('chunked' if chunked else None)
        assert reply.getheader('Content-Length') is None and reply.will_close
        if slow_reader:
            time.sleep(.5)
        assert reply.status == 200 and b'IFTS1:' in reply.read()
    finally:
        conn.close()
    request = urllib.request.Request(desktop + 'camera-trace', data=b'', headers={
        'Origin': desktop.rstrip('/'), 'X-iFruit-Setup': '1'})
    with opener.open(request, timeout=5) as response:
        report, = json.load(response)
    assert report['evicted'] == report['writes_evicted'] == 0
    assert all(0 <= e['queued_us'] <= e['at_us'] for e in report['decisions'])
    writes = report['slow_writes']
    assert sum(w['duration_us'] >= 80000 for w in writes) == report['writes_at_least_80ms']
    if slow_reader:
        assert report['writes_at_least_80ms'] > 0
        assert max(w['duration_us'] for w in writes) == report['max_write_us']
        print('Delayed HTTPS reader, longest write (us)', report['max_write_us'])
    assert sorted(e['published_us'] for e in report['decisions']) == list(range(1, 4501))
    print('Packaged Linux relay retained all 4,500 synthetic camera decisions')
    check_delivery(mobile, query['cert'][0], credentials)
    if game is not None:
        check_copy_resume(game, mobile, query['cert'][0], ctx, credentials)
    print('Packaged APK, install, web and Android QR targets, lifetimes, certificate pin, replacement and single use passed')


def set_android_port(http, url, value, expected=200):
    req = urllib.request.Request(url + 'android-port?port=' + value, data=b'', headers={
        'Origin': url.rstrip('/'), 'X-iFruit-Setup': '1'})
    try:
        with http.open(req, timeout=4) as response:
            assert response.status == expected, response.status
            return json.load(response)
    except urllib.error.HTTPError as error:
        error.close()
        assert error.code == expected, (error.code, expected)


def run(packaged, slow_reader=False):
    with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(('127.0.0.1', 0), Game) as game, ExitStack() as stack:
        # Android can poll the game while the browser fixture requests status.
        worker = threading.Thread(target=game.serve_forever, args=(.05,), daemon=True)
        worker.start()
        stack.callback(worker.join)
        stack.callback(game.shutdown)
        game.slow_reader = slow_reader
        game.capture = None
        folder = Path(tmp)
        config = folder / 'companion.json'
        config.write_text('{"token":"fixture-0123456789","pin":"0123"}')
        if packaged:
            release = ROOT / 'dist' / ('v' + (ROOT / 'VERSION').read_text().strip())
            helper = release / 'ifruit-relay-linux-x86_64'
        else:
            helper = folder / 'relay'
            subprocess.run(['go', 'build', '-mod=readonly', '-o', helper, '.'], cwd=NATIVE, check=True)
        launcher = folder / 'xdg-open'
        launcher.write_text('#!/bin/sh\nprintf "%s" "$1" > "$OUTPUT"\n')
        launcher.chmod(0o700)
        output = folder / 'url'
        env = dict(os.environ, PATH=tmp, IFRUIT_TLS='http', OUTPUT=str(output), IFRUIT_NO_BROWSER='0')
        if packaged:
            env['IFRUIT_CAMERA_TRACE'] = '1'
        http = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        # Use the same phone port across launches to exercise the saved endpoint.
        port = '0'
        mobile = None
        # Endpoint, whether setup should open, whether to record a new pairing.
        for endpoint, expected, pair in (
                ('default', True, True), ('default', False, False),
                ('custom', True, True), ('custom', False, False),
                ('switch', True, True), ('saved', False, False),
                ('default', True, True), ('unpair', False, False),
                ('default', True, True), ('missed', False, False),
                ('rotated', True, False),
                ('invalid', True, False)):
            env.pop('IFRUIT_ANDROID_PORT', None)
            env['IFRUIT_CAMERA_CHUNKED'] = '' if endpoint == 'custom' else '0'
            if endpoint == 'custom' and mobile is None:
                # Change only Android. The existing pairing marker must not hide setup.
                mobile = int(port)
                while mobile in (int(port), int(port) + 1000):
                    with socket.socket() as probe:
                        probe.bind(('127.0.0.1', 0))
                        mobile = probe.getsockname()[1]
            if endpoint == 'custom':
                env['IFRUIT_ANDROID_PORT'] = str(mobile)
            elif endpoint == 'invalid':
                env['IFRUIT_ANDROID_PORT'] = port
            elif endpoint == 'rotated':
                config.write_text('{"token":"fixture-0123456789","pin":"4567"}')
            output.unlink(missing_ok=True)
            with subprocess.Popen([helper, '--managed', '--config', config, '--address', '127.0.0.1',
                                   '--desktop-port', '0', '--port', port, '--vodka-port', str(game.server_port)],
                                  stdin=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env) as proc:
                try:
                    line = proc.stderr.readline()
                    desktop, port = re.findall(r'127[.]0[.]0[.]1:([0-9]+)', line)
                    url = 'http://127.0.0.1:' + desktop + '/'
                    with http.open(url, timeout=3) as response:
                        page = response.read()
                        assert b'Install Android app' in page and b'Pair a browser' in page
                        if endpoint == 'custom':
                            assert f'id="android-address">127.0.0.1:{mobile}<'.encode() in page
                            with socket.create_connection(('127.0.0.1', mobile), timeout=2):
                                pass
                        elif endpoint == 'invalid':
                            assert b'id="secure" disabled' in page
                            assert b'Unavailable. Check IFRUIT_ANDROID_PORT' in page
                    deadline = time.monotonic() + (3 if expected else .3)
                    while time.monotonic() < deadline and not (output.exists() and output.stat().st_size):
                        time.sleep(.01)
                    assert (output.read_text() if output.exists() else None) == (url if expected else None)
                    if endpoint == 'custom':
                        set_android_port(http, url, 'default', 409)
                        if pair:
                            peer_id, devices = check_devices(int(desktop), keep_peer=True, sockets=True)
                        else:
                            verify_status(devices)
                            revoke(int(desktop), peer_id)
                            print('Per-device decisions survived the managed relay restart')
                    if endpoint == 'switch':
                        for bad in ('', '0', '1023', '65536', port, '8.2', '+8000', '9012&port=9013'):
                            set_android_port(http, url, bad, 400)
                        with socket.socket() as occupied:
                            occupied.bind(('127.0.0.1', 0))
                            occupied.listen()
                            set_android_port(http, url, str(occupied.getsockname()[1]), 409)
                        with socket.create_connection(('127.0.0.1', int(port) + 1000), timeout=2):
                            pass
                        assert set_android_port(http, url, str(mobile))['address'] == f'127.0.0.1:{mobile}'
                        assert proc.poll() is None
                        with socket.socket() as probe:
                            assert probe.connect_ex(('127.0.0.1', int(port) + 1000)) != 0
                        if packaged:
                            check_packaged_pairing(http, url, port, mobile, release / 'iFruitCompanion.apk', slow_reader, game=game)
                        print('Live Android port change, conflict recovery and old listener shutdown passed')
                    if endpoint == 'saved':
                        assert f'id="android-address">127.0.0.1:{mobile}<'.encode() in page
                        assert set_android_port(http, url, 'default')['port'] == int(port) + 1000
                        assert not Path(str(config) + '.android-port').exists()
                        print('Saved Android port and default restoration passed')
                    if endpoint == 'missed':
                        # Reproduce a committed rotation with no acknowledgement to the relay.
                        replacement = config.with_suffix('.new')
                        replacement.write_text('{"token":"fixture-0123456789","pin":"4567"}')
                        replacement.replace(config)
                        for route in ('qr', 'secure-qr', 'android-link'):
                            req = urllib.request.Request(url + route, data=b'', headers={
                                'X-iFruit-Setup': '1', 'Origin': url.rstrip('/')})
                            try:
                                with http.open(req, timeout=3):
                                    raise AssertionError('issued a code for stale credentials')
                            except urllib.error.HTTPError as error:
                                assert error.code == 503
                                error.close()
                        assert proc.wait(timeout=6) == 0
                        print('Missed rotation blocked stale codes and retired the managed helper')
                    if endpoint == 'unpair':
                        marker = Path(str(config) + '.paired')
                        req = urllib.request.Request(url + 'unpair', data=b'', headers={
                            'X-iFruit-Setup': '1', 'Origin': url.rstrip('/')})
                        game.unpair_reply = b'{"ok":true}'
                        try:
                            with http.open(req, timeout=3):
                                raise AssertionError('ordinary status accepted as an unpair')
                        except urllib.error.HTTPError as error:
                            assert error.code == 503
                            error.close()
                        assert marker.is_file()
                        game.unpair_reply = b'{"ok":true,"unpaired":true}'
                        with http.open(req, timeout=3) as response:
                            assert response.status == 200 and json.load(response)['ok'] is True
                        assert proc.wait(timeout=4) == 0
                        assert not marker.exists()
                        print('Desktop unpair rejected ordinary status and restarted only after confirmation')
                    if pair:
                        status = urllib.request.Request(f'http://127.0.0.1:{port}/api/status',
                                                        headers={'Authorization': 'Bearer fixture-0123456789:0123'})
                        with http.open(status, timeout=3) as response:
                            assert response.read() == b'{}'
                        assert Path(str(config) + '.paired').is_file()
                        if packaged and endpoint == 'custom':
                            check_packaged_pairing(http, url, port, mobile, release / 'iFruitCompanion.apk',
                                                   slow_reader, chunked=True)
                finally:
                    proc.stdin.close()
                    try:
                        assert proc.wait(timeout=4) == 0
                    except subprocess.TimeoutExpired:
                        proc.kill()
                        raise
            addresses = [desktop, port]
            if endpoint in ('custom', 'switch', 'saved'):
                addresses.append(mobile)
            for address in addresses:
                with socket.socket() as probe:
                    probe.settimeout(1)
                    assert probe.connect_ex(('127.0.0.1', int(address))) != 0, 'orphan listener'
    print('First launch, saved pairing, Android endpoint changes, credential rotation and managed shutdown passed')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--packaged', action='store_true',
                        help='run the built Linux release and decode all three QR codes with zbarimg')
    parser.add_argument('--slow-reader', action='store_true',
                        help='pause the packaged HTTPS viewer to check socket backpressure tracing')
    args = parser.parse_args()
    if args.slow_reader and not args.packaged:
        parser.error('--slow-reader requires --packaged')
    run(args.packaged, args.slow_reader)
