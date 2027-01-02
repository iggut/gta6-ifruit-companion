"""Run the built APK against a loopback MJPEG fixture in a throwaway AVD."""
import base64
from contextlib import contextmanager
import hashlib
import io
import json
import os
import re
import shlex
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[2]
SDK = Path(os.getenv('ANDROID_HOME', Path.home() / 'Android/sdk'))
ADB = str(SDK / 'platform-tools/adb')
PORT = int(os.getenv('IFRUIT_EMULATOR_PORT', '5576'))
SERIAL = f'emulator-{PORT}'
APP = 'com.gta6.ifruit'
NAME = f'ifruit-test-{os.getpid()}'
HOME = (ROOT / 'docs/images/screenshot-pengvin-home.jpg').read_bytes()
LIGHT = (ROOT / 'docs/images/screenshot-pengvin-snapmatic-comments.jpg').read_bytes()


class Fixture(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def log_message(self, *args):
        pass

    def do_GET(self):
        server = self.server
        url = urllib.parse.urlsplit(self.path)
        args = dict(urllib.parse.parse_qsl(url.query))
        if (self.headers.get('Authorization') != 'Bearer fixture-0123456789:1234'
                or 't' in args or 'pin' in args):
            server.bad_auth = True
            self.send_error(401)
            return
        if url.path == '/api/ws':
            # The test controls exactly when each status snapshot arrives.
            key = self.headers['Sec-WebSocket-Key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11'
            accept = base64.b64encode(hashlib.sha1(key.encode()).digest()).decode()
            self.send_response(101)
            self.send_header('Upgrade', 'websocket')
            self.send_header('Connection', 'Upgrade')
            self.send_header('Sec-WebSocket-Accept', accept)
            self.end_headers()
            self.close_connection = True
            server.ws_connections.append(self.connection)
            server.ws_connection = self.connection
            server.upgrades += 1
            try:
                # Companion commands are short, masked, single-frame JSON.
                while True:
                    header = self.rfile.read(2)
                    if len(header) != 2 or header[0] == 0x88:
                        break
                    size = header[1] & 127
                    if header[0] not in (0x81, 0x89) or not header[1] & 128 or size >= 126:
                        server.events.append(('/api/ws', {'opcode': header[0] & 15}))
                        break
                    mask = self.rfile.read(4)
                    data = self.rfile.read(size)
                    if len(mask) != 4 or len(data) != size:
                        break
                    decoded = bytes(v ^ mask[i % 4] for i, v in enumerate(data))
                    if header[0] == 0x89:
                        # Echo control pings as the game does. A test can hold
                        # the reply behind older snapshots in the same stream.
                        pong = bytes((0x8a, size)) + decoded
                        held = getattr(server, 'hold_pongs', None)
                        if held is not None:
                            held.append((self.connection, pong))
                        else:
                            self.connection.sendall(pong)
                        continue
                    server.events.append(('/api/ws', json.loads(decoded)))
            except OSError:
                pass
            finally:
                server.ws_closed.append(self.connection)
            return
        if url.path == '/stream':
            server.streams += 1
            self.send_response(200)
            self.send_header('Content-Type', 'multipart/x-mixed-replace; boundary=frame')
            self.send_header('X-iFruit-Framing', 'jpeg-v1')
            self.end_headers()
            try:
                while True:
                    if server.visible and not server.paused:
                        image = server.image
                        self.wfile.write(b'--frame\r\nContent-Type: image/jpeg\r\nContent-Length: %d\r\n\r\n'
                                         % len(image) + image + b'\r\n')
                    time.sleep(.08)
            except OSError:
                return
        if url.path == '/api/status':
            server.polls.append(time.monotonic())
            if getattr(server, 'reject_status', 0):
                self.send_error(server.reject_status)
                return
            time.sleep(server.delay)
        if self.command == 'POST':
            server.events.append((url.path, args))
            if url.path == '/api/touch' and args.get('down') == '1':
                if server.reject_press:
                    server.reject_press = False
                    self.send_response(503)
                    self.send_header('Content-Length', '0')
                    self.end_headers()
                    return
                if server.delay_press:
                    time.sleep(server.delay_press)
            if url.path == '/api/lock':
                server.visible = False
            elif url.path == '/api/unlock':
                if server.interrupt_wake:
                    # Loading resumes between the status read and the command.
                    server.ready = server.interrupt_wake = False
                if not server.ready:
                    body = b'{"ok":false,"error":"loading"}'
                    self.send_response(503)
                    self.send_header('Content-Length', str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                    return
                server.visible = True
        data = json.dumps(self.status(server)).encode()
        self.send_response(200)
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        try:
            self.wfile.write(data)
        except (BrokenPipeError, ConnectionResetError):
            # A pause can deliberately cancel an in-flight status poll.
            if url.path != '/api/status':
                raise

    do_POST = do_GET

    @staticmethod
    def status(server):
        # Polls and pushes see the same page, active prompt and decreasing deadline.
        status = dict(ok=True, game_hooked=server.ready, unlocked=True, batch_input=True,
                      phone_visible=server.visible, touch=server.touch, viewer=getattr(server, "viewer", True),
                      view_only=server.view_only, camera=server.camera, ws=server.ws, header_auth=True)
        if server.menu_touch:  # Older servers omit the field entirely.
            status['menu_touch'] = True
        if getattr(server, 'game_controls', False):
            status['game_controls'] = True
        if getattr(server, 'catalog_search', None):
            status.update(confirm_touch=True, catalog_search=server.catalog_search)
        if hasattr(server, 'swipe_pages'):
            status['swipe_pages'] = server.swipe_pages
        if getattr(server, 'tap_select', False):
            status['tap_select'] = True
        if server.landscape:
            status['landscape'] = True
        if getattr(server, 'app_controls', 0):
            status['app_controls'] = server.app_controls
        if getattr(server, 'back_only', False):
            status['back_only'] = True
        if getattr(server, 'text_input', False):
            status['text_input'] = True
            if getattr(server, 'text_clear', False):
                status['text_clear'] = True
        if getattr(server, 'drive_dashboard', False):
            status['drive_dashboard'] = True
            # Opening video also polls HTTP. It must describe the same vehicle
            # as the status pushes or the poll signals that the driver exited.
            if getattr(server, 'drive', None) is not None:
                status['drive'] = server.drive
        if server.standby_notices:
            status['standby_notices'] = True
            status['notice'] = current_notice(server)
            status.update(getattr(server, 'live_prompt', {}))
        if server.managed_app:
            status['managed_app'] = True
            status['route_id'] = 4294967295
        if server.frame_route is not None:
            status.update(frame_routes=True, scoped_input=True, route_id=server.frame_route)
        return status


def adb(*args, timeout=20):
    return subprocess.check_output([ADB, '-s', SERIAL, *map(str, args)], timeout=timeout)


def shell(*args):
    return adb('shell', *args).decode().strip()


def wait_for(condition, timeout=8):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if condition():
            return
        time.sleep(.15)
    raise AssertionError(f'timed out at {condition.__code__.co_firstlineno}')


def posture(opened):
    # The Android 36 default image reports the new hinge state while often
    # retaining its full virtual framebuffer. Set the two windows separately.
    command = 'unfold' if opened else 'fold'
    assert b'OK' in adb('emu', command)
    state = 'OPENED' if opened else 'CLOSED'
    match = re.search(r"identifier=(\d+), name='" + state + "'", shell("cmd device_state print-states"))
    assert match, 'Missing foldable AVD state ' + state
    wait_for(lambda: shell('cmd device_state print-state') == match[1])
    size = (1968, 2184) if opened else (1080, 2520)
    shell('wm size %dx%d' % size)
    return size


def views():
    for attempt in range(4):
        path = f'/data/local/tmp/layout-{time.monotonic_ns()}.xml'
        xml = shell(f'uiautomator dump {path} >/dev/null 2>&1; cat {path} 2>/dev/null || true')
        if xml:
            nodes = {e.get('resource-id').split('/')[-1]: e for e in ET.fromstring(xml).iter('node')
                     if e.get('resource-id', '').startswith(APP + ':id/')}
            if nodes:
                return nodes
        time.sleep(.4)
    raise AssertionError('No app UI in ' + shell('dumpsys window | grep mCurrentFocus'))


def tap(node):
    x1, y1, x2, y2 = map(int, re.findall(r'\d+', node.get('bounds')))
    shell('input', 'tap', (x1+x2)//2, (y1+y2)//2)


def screen_png():
    raw = adb('exec-out', 'screencap', '-p')
    signature = b'\x89PNG\r\n\x1a\n'
    if raw.startswith(signature):
        return raw
    # Some foldables write this warning to the same pipe as the PNG.
    if raw.startswith(b'[Warning] Multiple displays were found,'):
        offset = raw.find(signature, 0, 4096)
        if offset > 0:
            return raw[offset:]
    raise ValueError('Unexpected screencap output, expected a PNG')


def screenshot():
    return Image.open(io.BytesIO(screen_png())).convert('RGB')


def capture(name):
    """Opt-in README captures, always from this test's disposable AVD and fake pairing."""
    output = os.getenv('IFRUIT_SCREENSHOTS')
    if output:
        folder = Path(output)
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f'android-{name}.png').write_bytes(screen_png())


def show_page(f, name, image):
    f.image = image
    expected = Image.open(io.BytesIO(image)).convert('L').resize((128, 256))

    def complete_page():
        actual = screenshot().crop((0, 180, 1080, 2340)).convert('L').resize(expected.size)
        # Compare the scrollable body, excluding controls and the top bar.
        diff = ImageChops.difference(expected, actual).crop((6, 25, 122, 210))
        return sum(diff.histogram()[30:]) < 200

    try:
        wait_for(complete_page)
    except AssertionError:
        capture(name + '-timeout')
        raise
    capture(name)
    print(f'Android page body matched {name}', flush=True)


def test_menu_touch(f, launch, pages):
    f.image = pages[0][1]
    f.touch = f.menu_touch = True
    f.view_only = False
    before = len(f.polls)
    wait_for(lambda: len(f.polls) >= before + 2)
    shell('input tap 540 2460')
    sheet = views()
    # Connection stats can grow as the transport and camera state change.
    # The title should still fit on one line inside the close button's height.
    def height(key):
        _, top, _, bottom = map(int, re.findall(r'-?\d+', sheet[key].get('bounds')))
        return bottom - top
    assert 0 < height('controlsTitle') <= height('closeControls'), sheet['controlsTitle']
    hint = sheet['gestureHint'].get('text')
    assert 'Tap a menu item' in hint and 'scroll' in hint and 'two fingers' in hint, hint
    assert not {'btnAction', 'btnY', 'btnLock'} & sheet.keys()
    for key in ('btnBack', 'btnSelect', 'btnLb', 'btnRb', 'btnSetup'):
        assert sheet[key].get('enabled') == 'true', key
    capture('menu-controls')
    tap(sheet['btnSelect'])
    wait_for(lambda: len(f.events) >= 1)
    assert [(path, a.get('btn')) for path, a in f.events] == [('/api/input', 'A')], f.events

    for name, image in pages:
        show_page(f, name, image)
        f.events.clear()
        # The 512x1024 display occupies y=180..2340. Touch a visible row on each page.
        y = 828 if name == 'contractor' else 612
        shell('input', 'tap', 540, y)
        wait_for(lambda: len(f.events) >= 2)
        assert [(path, a.get('down')) for path, a in f.events] == [
            ('/api/touch', '1'), ('/api/touch', '0')], f.events
        assert all(float(a['x']) == .5 and float(a['y']) == (y-180)/2160
                   and 'cancel' not in a and 'held_ms' not in a for _, a in f.events), f.events
        f.events.clear()
        shell('input swipe 540 1476 540 828 350')
        wait_for(lambda: any(a.get('down') == '0' for _, a in f.events))
        assert all(p == '/api/touch' and 'cancel' not in a and 'held_ms' not in a
                   for p, a in f.events), f.events
        assert all(a['down'] == '1' for _, a in f.events[:-1])
        assert float(f.events[0][1]['y']) == .6 and float(f.events[-1][1]['y']) == .3, f.events
        f.events.clear()
        shell('input keyevent BACK')
        wait_for(lambda: len(f.events) >= 1)
        assert [(path, a.get('btn')) for path, a in f.events] == [('/api/input', 'B')], f.events

    # A stationary press carries its local duration only on the final lift.
    for end in (828, 1476):
        f.events.clear()
        shell('input', 'swipe', 540, 828, 540, end, 950)
        wait_for(lambda: any(a.get('down') == '0' for _, a in f.events))
        assert all(p == '/api/touch' and 'cancel' not in a for p, a in f.events), f.events
        assert all('held_ms' not in a for _, a in f.events[:-1]), f.events
        release = f.events[-1][1]
        if end == 828:
            assert 800 <= int(release.get('held_ms', '0')) <= 30000, release
        else:
            assert 'held_ms' not in release, release

    # Leaving the Android app must leave the in-game menu alone.
    f.events.clear()
    shell('input keyevent HOME')
    time.sleep(.6)
    before = len(f.polls)
    shell(*launch)
    wait_for(lambda: len(f.polls) >= before + 2)
    assert f.visible and not f.events and 'handle' in views(), f.events

    # Both screens advertise touch. Changing only menu_touch must cancel the
    # old contact, and its physical lift must never select a home icon.
    shell('input motionevent DOWN 540 828')
    try:
        wait_for(lambda: len(f.events) >= 1)
        f.menu_touch = False
        f.image = HOME
        wait_for(lambda: len(f.events) >= 2)
    finally:
        shell('input motionevent UP 540 828')
    show_page(f, 'menu-return-home', HOME)
    shell('input tap 540 1260')
    wait_for(lambda: len(f.events) >= 4)
    assert all('held_ms' not in a for _, a in f.events), f.events
    assert [(p, a.get('down'), a.get('cancel')) for p, a in f.events] == [
        ('/api/touch', '1', None), ('/api/touch', '0', '1'),
        ('/api/touch', '1', None), ('/api/touch', '0', None)], f.events
    shell('input tap 540 2460')
    sheet = views()
    assert 'Touch the screen directly' in sheet['gestureHint'].get('text')
    assert all(sheet[key].get('enabled') == 'true' for key in ('btnAction', 'btnY', 'btnLock'))
    shell('input keyevent BACK')
    print('Menu touch, scroll, Back, backgrounding and safe return to home passed', flush=True)


def test_frame_handoff(f, pages):
    """Force both orderings over the actual JPEG proxy and Android UI."""
    def tagged(image, route):
        assert image.startswith(b'\xff\xd8')
        return image[:2] + b'\xff\xef\x00\x10IFRT1:%08X' % route + image[2:]

    def status(route):
        before = len(f.polls)
        f.frame_route = route
        wait_for(lambda: len(f.polls) >= before + 2)

    def tap_row(route=None):
        f.events.clear()
        shell('input tap 540 828')
        if route is not None:
            wait_for(lambda: len(f.events) >= 2)
            assert [(path, args.get('down'), args.get('route_id')) for path, args in f.events] == [
                ('/api/touch', d, str(route)) for d in ('1', '0')], f.events
        else:
            time.sleep(.22)
            assert not f.events, f.events

    f.menu_touch = f.touch = True
    f.back_only = True
    f.image = tagged(pages[0][1], 39)
    status(39)
    show_page(f, 'frame-splash', f.image)
    assert 'Back available' in views()['handle'].get('content-desc', '')
    tap_row()
    shell('input swipe 540 1400 540 780 200')
    shell('input tap 540 2460')
    sheet = views()
    assert 'Only Back is available' in sheet['gestureHint'].get('text')
    assert not {'btnAction', 'btnY', 'btnLock', 'btnLb', 'btnRb', 'btnSelect'} & sheet.keys()
    assert sheet['btnBack'].get('enabled') == 'true' and not f.events
    capture('frame-splash-controls')
    tap(sheet['btnBack'])
    wait_for(lambda: len(f.events) >= 1)
    assert [(p, a.get('btn'), a.get('route_id')) for p, a in f.events] == [
        ('/api/input', 'B', '39')], f.events
    f.back_only = False
    f.events.clear()
    f.image = tagged(pages[0][1], 40)
    status(40)
    show_page(f, 'frame-menu', f.image)
    assert not f.events, 'startup tap leaked into the interactive menu'
    assert views()['handle'].get('content-desc') == 'Phone controls'
    # A submenu can become actionable while retaining its frame ID. Wait
    # through the timeout and keep the sheet open when ownership returns.
    f.menu_touch = f.touch = False
    f.view_only = True
    # Native dialing is read-only. Its hint must clear on the same route
    # when a host omits the optional field again.
    f.game_controls = True
    status(40)
    wait_for(lambda: 'Use game controls' in views()['handle'].get('content-desc', ''))
    tap_row()
    f.game_controls = False
    status(40)
    tap_row()
    shell('input tap 540 2460')
    wait_for(lambda: 'View only' in views()['gestureHint'].get('text'))
    f.menu_touch = f.touch = True
    f.view_only = False
    status(40)
    assert 'Tap a menu item' in views()['gestureHint'].get('text')
    shell('input keyevent BACK')
    assert not f.events, 'read-only tap leaked into the newly enabled menu'
    tap_row(40)

    # Keep status and video live while the HTTP press response stalls.
    # The queued lift must clean up the contact without selecting the row.
    f.events.clear()
    f.delay_press = .65
    try:
        shell('input tap 540 828')
        wait_for(lambda: len(f.events) >= 2)
    finally:
        f.delay_press = 0
    assert [(p, a.get('down'), a.get('route_id'), a.get('cancel')) for p, a in f.events] == [
        ('/api/touch', '1', '40', None), ('/api/touch', '0', '40', '1')], f.events
    tap_row(40)
    assert all('cancel' not in a for _, a in f.events), f.events

    # A rejected HTTP press must not turn the rest of a drag into another
    # press and a selection. After cleanup a separate tap works normally.
    f.events.clear()
    f.reject_press = True
    shell('input swipe 540 828 540 1476 450')
    wait_for(lambda: len(f.events) >= 2)
    time.sleep(.2)
    assert [(p, a.get('down'), a.get('route_id'), a.get('cancel')) for p, a in f.events] == [
        ('/api/touch', '1', '40', None), ('/api/touch', '0', '40', '1')], f.events
    tap_row(40)
    assert all('cancel' not in a for _, a in f.events), f.events

    # Status races ahead of the picture. A tap and hardware Back must not
    # activate anything until a correctly stamped image has been painted.
    status(41)
    tap_row()
    shell('input keyevent BACK')
    time.sleep(.15)
    assert not f.events, f.events
    show_page(f, 'frame-status-first', tagged(pages[-1][1], 41))
    tap_row(41)
    # Video now arrives before the status and is followed by a stale image.
    show_page(f, 'frame-video-first', tagged(HOME, 42))
    tap_row()
    f.image = tagged(LIGHT, 41)
    time.sleep(.2)
    assert screenshot().getpixel((540, 220))[0] < 200
    status(42)
    show_page(f, 'frame-matched', tagged(HOME, 42))
    tap_row(42)
    # An older response cannot roll controls back once the page is drawn.
    status(41)
    tap_row(42)
    status(42)

    # Private app with no readable image. Status remains current and a
    # later home frame should restore interaction without reconnecting.
    f.events.clear()
    f.menu_touch = f.touch = False
    f.view_only = f.paused = True
    status(43)
    wait_for(lambda: views().get('status', {}).get('text') == 'Use the in-game phone')
    assert not {'handle', 'btnSelect', 'camPhoto'} & views().keys()
    capture('frame-unavailable')
    shell('input tap 540 1260')
    shell('input keyevent BACK')
    assert not f.events and views().get('status', {}).get('text') == 'Use the in-game phone', f.events
    f.touch = True
    f.view_only = False
    f.image = tagged(HOME, 44)
    f.paused = False
    status(44)
    show_page(f, 'frame-available', f.image)
    test_held_back(f, status)
    tap_row(44)
    assert all('cancel' not in a for _, a in f.events), f.events
    test_landscape(f, tagged, status)
    tap_row(46)
    assert all('cancel' not in a for _, a in f.events), f.events
    f.events.clear()
    # The device is upright again. A downward motion over a clockwise
    # packed directional page is a move to the right in app space.
    f.landscape = f.managed_app = True
    f.touch = False
    f.image = tagged(pages[-1][1], 47)
    status(47)
    shell('input swipe 540 900 540 1040 250')
    wait_for(lambda: len(f.events) >= 1)
    assert [(p, a.get('btn'), a.get('route_id')) for p, a in f.events] == [
        ('/api/input', 'RIGHT', '47')], f.events
    test_app_controls(f, tagged, status, pages[0][1])
    f.landscape = f.managed_app = False
    f.touch = True
    f.camera = True
    f.image = tagged(HOME, 52)
    status(52)
    f.events.clear()
    buttons = views()
    tap(buttons['camZoomIn'])
    shell('input swipe 220 600 660 600 250')
    wait_for(lambda: any(p == '/api/camera' and a.get('action') == 'zoom_in' for p, a in f.events)
             and any(p == '/api/look' and abs(float(a['dx'])) > 2 for p, a in f.events))
    assert all(a.get('route_id') == '52' for p, a in f.events), f.events
    # Closing and reopening between polls must also cancel a held shutter.
    x1, y1, x2, y2 = map(int, re.findall(r'\d+', buttons['camPhoto'].get('bounds')))
    pos = f'{(x1+x2)//2} {(y1+y2)//2}'
    shell('input motionevent DOWN ' + pos)
    try:
        f.image = tagged(HOME, 54)
        status(54)
    finally:
        shell('input motionevent UP ' + pos)
    assert 'camPhoto' in views() and not any(a.get('action') == 'take' for _, a in f.events), f.events
    f.camera = False
    print('Scoped HTTP zoom, camera pan and stale shutter cancellation passed', flush=True)
    test_held_sheet_buttons(f, tagged, status)
    test_page_controls(f, tagged, status, pages[0][1])
    status(None)
    f.image = HOME
    f.events.clear()
    print('Frame-bound menu taps, late video, status changes and legacy recovery passed', flush=True)


def test_page_controls(f, tagged, status, page):
    """Page labels belong to the displayed VISE menu, never to its successor."""
    def buttons(paged):
        sheet = views()
        for key, label, original in [('btnLb', 'Previous', 'LB'), ('btnRb', 'Next', 'RB')]:
            assert sheet[key].get('text') == (label if paged else original), sheet[key].attrib
            assert sheet[key].get('content-desc', '') == (label + ' page' if paged else '')
        assert ('next page' in sheet['gestureHint'].get('text')) == paged
        return sheet

    f.events.clear()
    f.menu_touch = f.swipe_pages = True
    f.image = tagged(page, 59)
    status(59)
    shell('input tap 540 2460')
    buttons(True)
    # Video advances before status. Keep video live through slow UI dumps
    # so the reconnect watchdog cannot close the sheet under test.
    f.image = tagged(page, 60)
    time.sleep(.3)
    assert buttons(False)['btnRb'].get('enabled') == 'false'
    f.swipe_pages = 'true'
    status(60)
    assert 'scroll' in buttons(False)['gestureHint'].get('text')
    f.swipe_pages = True
    status(60)
    for key, command in [('btnRb', 'RB'), ('btnLb', 'LB')]:
        sheet = buttons(True)
        assert 'Swipe left' in sheet['gestureHint'].get('text')
        capture('page-controls')
        tap(sheet[key])
        wait_for(lambda: len(f.events) >= 1)
        assert [(p, a.get('btn'), a.get('route_id')) for p, a in f.events] == [
            ('/api/input', command, '60')], f.events
        f.events.clear()
        shell('input tap 540 2460')

    # A mod may also use tap-to-select or draw a wide, clockwise-packed page.
    f.tap_select = f.landscape = True
    status(60)
    sheet = views()
    hint = sheet['gestureHint'].get('text')
    assert 'Swipe up for the next page' in hint and 'select the highlight' in hint, hint
    assert not {'btnLb', 'btnRb'} & sheet.keys()
    f.tap_select = f.landscape = False
    status(60)
    button = buttons(True)['btnRb']
    x1, y1, x2, y2 = map(int, re.findall(r'\d+', button.get('bounds')))
    pos = f'{(x1+x2)//2} {(y1+y2)//2}'
    shell('input motionevent DOWN ' + pos)
    try:
        del f.swipe_pages
        f.menu_touch = False
        f.image = tagged(HOME, 61)
        status(61)
    finally:
        shell('input motionevent UP ' + pos)
    assert 'Touch the screen directly' in buttons(False)['gestureHint'].get('text')
    shell('input keyevent BACK')
    assert not f.events, f.events
    print('Page controls matched picture and orientation, held Next cancelled on return home', flush=True)


def test_held_back(f, status):
    # Native pages can retain their route through Back. A held finger must
    # never lift as Select on the page that just came into view.
    f.events.clear()
    shell('input motionevent DOWN 540 828')
    try:
        wait_for(lambda: len(f.events) >= 1)
        shell('input keyevent BACK')
        wait_for(lambda: any(a.get('btn') == 'B' for _, a in f.events))
    finally:
        shell('input motionevent UP 540 828')
    time.sleep(.2)
    assert [(p, a.get('down'), a.get('cancel'), a.get('btn'), a.get('route_id'))
            for p, a in f.events] == [
        ('/api/touch', '1', None, None, '44'),
        ('/api/touch', '0', '1', None, '44'),
        ('/api/input', None, None, 'B', '44')], f.events

    # In controller mode, hold past the X timer, then move and lift.
    # Neither the timer nor the rest of the swipe may survive Back.
    f.touch = False
    status(44)
    f.events.clear()
    shell('input motionevent DOWN 540 828')
    try:
        shell('input keyevent BACK')
        wait_for(lambda: any(a.get('btn') == 'B' for _, a in f.events))
        time.sleep(.5)
        shell('input motionevent MOVE 855 828')
    finally:
        shell('input motionevent UP 855 828')
    time.sleep(.2)
    assert [(p, a.get('btn'), a.get('route_id')) for p, a in f.events] == [
        ('/api/input', 'B', '44')], f.events
    f.touch = True
    status(44)
    print('Hardware Back cancelled held native and controller contacts on the same route', flush=True)


def test_held_sheet_buttons(f, tagged, status):
    # Even identical pixels on two native pages have distinct input owners.
    f.image = tagged(HOME, 55)
    status(55)
    f.events.clear()
    shell('input tap 540 2460')
    for route, key in enumerate(('btnSelect', 'btnBack', 'btnLock'), start=56):
        button = views()[key]
        assert button.get('enabled') == 'true', key
        x1, y1, x2, y2 = map(int, re.findall(r'\d+', button.get('bounds')))
        pos = f'{(x1+x2)//2} {(y1+y2)//2}'
        shell('input motionevent DOWN ' + pos)
        try:
            f.image = tagged(HOME, route)
            status(route)
        finally:
            shell('input motionevent UP ' + pos)
        assert not f.events, (key, f.events)
    sheet = views()
    assert not f.events, f.events
    tap(sheet['btnSelect'])
    wait_for(lambda: len(f.events) >= 1)
    assert [(p, a.get('btn'), a.get('route_id')) for p, a in f.events] == [
        ('/api/input', 'A', '58')], f.events
    print('Held Select, Back and Stow cancelled, fresh Select delivered once', flush=True)


def test_app_controls(f, tagged, status, page):
    """Exercise scoped controls on a managed page and a direct touch page."""
    def sent(command, route):
        wait_for(lambda: len(f.events) >= 1)
        assert [(p, a.get('btn'), a.get('route_id')) for p, a in f.events] == [
            ('/api/input', command, str(route))], f.events
        f.events.clear()

    def turn(side):
        shell(f'wm user-rotation lock {side}')
        expected = (2520, 1080) if side else (1080, 2520)
        wait_for(lambda: screenshot().size == expected)
        time.sleep(.45)

    def sheet():
        shell('input tap 540 2460')
        buttons = views()
        assert not {'btnAction', 'btnY', 'btnLock', 'btnLb', 'btnRb'} & buttons.keys()
        return buttons

    # The app opens sideways while Android remains in portrait. A fresh
    # status is not a request to rotate the game into portrait.
    f.events.clear()
    f.app_controls = 7
    f.image = tagged(page, 48)
    status(48)
    for key, command in [('First', 'FIRST'), ('Second', 'SECOND'), ('WheelUp', 'WHEEL_UP'),
                         ('WheelDown', 'WHEEL_DOWN'), ('Rotate', 'PORTRAIT')]:
        buttons = sheet()
        assert not f.events, f.events
        if key == 'First':
            capture('app-controls')
        tap(buttons['btnApp' + key])
        sent('APP_' + command, 48)

    # A button held across an app handoff cannot fire on the next app.
    buttons = sheet()
    x1, y1, x2, y2 = map(int, re.findall(r'\d+', buttons['btnAppFirst'].get('bounds')))
    pos = f'{(x1+x2)//2} {(y1+y2)//2}'
    shell('input motionevent DOWN ' + pos)
    try:
        f.managed_app = f.landscape = False
        f.menu_touch = f.touch = True
        f.image = tagged(page, 49)
        status(49)
    finally:
        shell('input motionevent UP ' + pos)
    assert 'btnAppFirst' in views() and not f.events, f.events

    auto_rotate = shell('settings get system accelerometer_rotation') == '1'
    try:
        turn(1)  # sheet still open
        assert not f.events, f.events
        shell('input keyevent BACK')
        turn(0)  # already upright
        assert not f.events, f.events
        turn(1)
        sent('APP_LANDSCAPE', 49)
        f.landscape = True
        f.app_controls = 4
        f.image = tagged(page, 50)
        status(50)
        turn(0)
        sent('APP_PORTRAIT', 50)
        buttons = sheet()
        assert 'btnAppRotate' in buttons
        assert not {'btnAppFirst', 'btnAppSecond', 'btnAppWheelUp', 'btnAppWheelDown'} & buttons.keys()
        shell('input keyevent BACK')
        f.landscape = False
        status(51)  # status first, but still displaying the old page
        turn(1)
        assert not f.events, f.events
    finally:
        f.app_controls = 0
        f.menu_touch = False
        turn(0)
        if auto_rotate:
            shell('wm user-rotation free')
    print('App buttons, wheel, explicit and automatic turns, stale controls and frame checks passed', flush=True)


def test_landscape(f, tagged, status):
    # Asymmetric quadrants distinguish the two rotations, mirroring, stretching
    # and cropping. The wire still carries a 512x1024 clockwise-packed JPEG.
    page = Image.new('RGB', (1024, 512))
    page.paste((230, 60, 50), (0, 0, 256, 320))
    page.paste((50, 180, 80), (256, 0, 1024, 320))
    page.paste((60, 90, 230), (0, 320, 256, 512))
    page.paste((235, 200, 60), (256, 320, 1024, 512))
    packed = io.BytesIO()
    page.transpose(Image.Transpose.ROTATE_270).save(packed, format='JPEG', quality=95)

    def upright():
        screen = screenshot()
        if screen.size != (2520, 1080):
            return False
        # Fit x=180..2340, y=0..1080. Probe both sides of the two colour
        # boundaries at (720,675) as well as the outer edges of the page.
        for x in (228, 696, 744, 2292):
            for y in (144, 651, 699, 918):
                expected = page.getpixel(((x-180)*1024//2160, y*512//1080))
                if max(abs(a-b) for a, b in zip(expected, screen.getpixel((x, y)))) > 20:
                    return False
        return True

    def contact(command):
        shell(command)
        wait_for(lambda: any(a.get('down') == '0' for _, a in f.events))
        assert all(p == '/api/touch' and a.get('route_id') == '45' and 'cancel' not in a
                   and 'held_ms' not in a for p, a in f.events), f.events
        assert all(a['down'] == '1' for _, a in f.events[:-1]), f.events
        points = [(float(a['x']), float(a['y'])) for _, a in f.events]
        f.events.clear()
        return points

    f.events.clear()
    auto_rotate = shell('settings get system accelerometer_rotation') == '1'
    try:
        shell('wm user-rotation lock 1')
        wait_for(lambda: screenshot().size == (2520, 1080))
        f.landscape = f.menu_touch = True
        status(45)
        # The previous portrait frame is still on the wire. Even Back must
        # wait for a matching image before it can enter the new app.
        shell('input tap 1260 540')
        shell('input keyevent BACK')
        f.image = tagged(packed.getvalue(), 45)
        wait_for(upright)
        capture('landscape-menu')
        shell('input tap 90 160')
        shell('input tap 2430 160')
        time.sleep(.2)
        assert not f.events, f.events
        # The handle sits inside the right margin and leaves the last
        # row of the actual page tappable.
        shell('input tap 2470 540')
        assert 'btnBack' in views() and not f.events
        shell('input keyevent BACK')
        wait_for(upright)
        points = contact('input tap 1260 1026')
        assert points == [(.05, .5), (.05, .5)], points

        # Display fractions (u,v) map back to wire fractions (1-v,u).
        points = contact('input tap 828 270')
        assert points == [(.75, .3), (.75, .3)], points
        points = contact('input swipe 1800 432 720 756 350')
        assert len(points) > 2 and points[0] == (.6, .75) and points[-1] == (.3, .25), points
        assert all(abs(x - (.15 + .6*y)) < .003 for x, y in points), points
        # Start just inside the fitted picture, clear of the system edge.
        # Reversing or turning down after Back arms must never dispatch a
        # button or replay a finger in the menu below it.
        for end in ('253 400', '390 760'):
            shell('input motionevent DOWN 198 400')
            try:
                shell('input motionevent MOVE 390 400')
                shell('input motionevent MOVE ' + end)
            finally:
                shell('input motionevent UP ' + end)
            time.sleep(.2)
            assert not f.events, f.events
        shell('input swipe 198 400 490 400 300')
        wait_for(lambda: len(f.events) >= 1)
        time.sleep(.25)
        assert [(p, a.get('btn'), a.get('route_id')) for p, a in f.events] == [
            ('/api/input', 'B', '45')], f.events
        f.events.clear()
        print('Reversed and interrupted edge swipes cancelled, one complete Back passed', flush=True)
        shell('input keyevent BACK')
        wait_for(lambda: len(f.events) >= 1)
        assert [(p, a.get('btn'), a.get('route_id')) for p, a in f.events] == [
            ('/api/input', 'B', '45')], f.events

        # Returning the device to portrait must cancel the original contact
        # even when the app itself has not changed routes.
        f.events.clear()
        f.app_controls = 4
        status(45)
        shell('input motionevent DOWN 828 270')
        try:
            wait_for(lambda: len(f.events) >= 1)
            shell('wm user-rotation lock 0')
            wait_for(lambda: screenshot().size == (1080, 2520))
            wait_for(lambda: len(f.events) >= 2)
        finally:
            shell('input motionevent UP 828 270')
            f.app_controls = 0
        f.landscape = f.menu_touch = False
        status(46)
        show_page(f, 'landscape-return-home', tagged(HOME, 46))
        assert [(p, a.get('down'), a.get('route_id'), a.get('cancel')) for p, a in f.events] == [
            ('/api/touch', '1', '45', None), ('/api/touch', '0', '45', '1')], f.events
    finally:
        shell('wm user-rotation lock 0')
        if auto_rotate:
            shell('wm user-rotation free')
    print('Landscape pixels, margins, touch mapping, Back and rotation cancellation passed', flush=True)


def push_json(f, event, connection=None):
    data = json.dumps(event).encode()
    length = bytes([len(data)]) if len(data) < 126 else b'\x7e' + len(data).to_bytes(2, 'big')
    (connection or f.ws_connection).sendall(b'\x81' + length + data)


def phone_editor(f):
    def page(route, editable=True):
        f.text_input = editable
        f.frame_route = route
        f.image = HOME[:2] + b'\xff\xef\x00\x10IFRT1:%08X' % route + HOME[2:]
        refresh()

    def refresh():
        push_json(f, dict(Fixture.status(f), t='status'))

    def press(name):
        refresh()
        tap(views()[name])
        time.sleep(.4)

    f.events.clear()
    f.touch = f.menu_touch = f.managed_app = False
    f.view_only = True
    page(46)
    wait_for(lambda: views()['handle'].get('content-desc') == 'Text input. Phone controls')
    x, y = (n // 2 for n in screenshot().size)
    shell('input', 'swipe', x, y, x, y + 160, 160)
    assert 'phoneText' not in views() and not f.events, 'A drag opened the keyboard or sent input'
    press('stream')
    editor = views()
    assert editor.get('phoneText', {}).get('focused') == 'true', 'A tap must focus the active field'
    assert not f.events, 'Opening the keyboard must be local'
    assert 'btnClearSearch' not in editor, 'Unknown field gained a delete action'
    shell('input text keyboard')
    press('btnAccept')
    assert not f.events, 'Confirm must stay disabled while the draft has text'
    press('btnInsert')
    wait_for(lambda: f.events)
    assert f.events == [('/api/ws', dict(t='phone_text', action='insert', route_id=46, text='keyboard'))]
    press('handle')
    press('btnAccept')
    wait_for(lambda: len(f.events) == 2)
    assert f.events[-1] == ('/api/ws', dict(t='phone_text', action='accept', route_id=46))
    press('handle')
    assert views()['phoneText'].get('focused') == 'true'
    shell('input text stale')
    page(47, False)
    wait_for(lambda: 'phoneText' not in views())
    assert 'btnSetup' in views()
    f.text_clear = True
    page(48)
    wait_for(lambda: 'phoneText' in views())
    replacement = views()['phoneText']
    assert replacement.get('text') != 'stale'
    assert replacement.get('focused') != 'true', 'A new page must not open the keyboard'
    press('phoneText')
    assert views()['phoneText'].get('focused') == 'true'
    press('btnClearSearch')
    wait_for(lambda: len(f.events) == 3)
    assert f.events[-1] == ('/api/ws', dict(t='phone_text', action='clear', route_id=48))
    assert views()['phoneText'].get('focused') == 'true', 'Clear interrupted typing'
    shell('input text replacement')
    press('btnClearSearch')
    assert len(f.events) == 3, 'Clear must stay disabled with a local draft'
    press('btnInsert')
    wait_for(lambda: len(f.events) == 4)
    assert f.events[-1] == ('/api/ws', dict(t='phone_text', action='insert', route_id=48, text='replacement'))
    updated = views()
    assert updated['phoneText'].get('focused') == 'true'
    assert updated['phoneText'].get('text') != 'replacement'
    assert updated['btnAccept'].get('enabled') == 'true'
    press('btnEditBack')
    wait_for(lambda: len(f.events) == 5)
    assert f.events[-1] == ('/api/ws', dict(t='phone_text', action='back', route_id=48))
    f.view_only = f.text_input = f.text_clear = False
    f.touch = True
    print('Phone keyboard, separate confirmation and draft cancellation passed', flush=True)


def current_notice(f):
    alert = getattr(f, 'stow_notice', None)
    if alert:
        deadline, notice = alert
        remaining = int((deadline - time.monotonic()) * 1000)
        if remaining > 0:
            return dict(notice, remaining_ms=remaining)
    return None


OUTGOING_CUES = ('ringback', 'pickup', 'hangup')


class SoundProbe:
    """Only opt in on the disposable AVD. Observe successful SoundPool starts, never notice text."""
    def __init__(self, f):
        self.f = f
        self.pid = shell('pidof', '-s', APP)
        assert self.pid.isdigit()
        self.expected = []

    def send(self, id_, cue):
        push_json(self.f, dict(t='phone_sound', id=id_, cue=cue))

    def plays(self):
        logs = adb('logcat', '-d', '-b', 'main', '--pid=' + self.pid, '-v', 'raw',
                   'iFruitAudio:D', '*:S').decode()
        return re.findall(r'^played (\w+)$', logs, re.MULTILINE)

    def expect(self, *cues):
        self.expected.extend(cues)
        if cues:
            wait_for(lambda: len(self.plays()) >= len(self.expected), timeout=4)
        time.sleep(.3)  # Also catch duplicates or invalid cues queued behind the expected ones.
        actual = self.plays()
        assert actual == self.expected, (actual, self.expected)


def test_operator_lines(f, sounds):
    """Exercise every packaged Help Me! clip, including uncommon dispatch replies."""
    for number, line, volume in ((0, 'answer', 30), (1798, 'fire', 0), (1799, 'help_ems.ogg', 30)):
        push_json(f, dict(t='phone_voice', id=number, line=line, volume=volume))
    sounds.send(1799, 'help_answer')
    sounds.expect()
    for seq, line in enumerate(('answer', 'police', 'ems', 'fire', 'tow', 'busy', 'bye'), 1800):
        event = dict(t='phone_voice', id=seq, line=line, volume=30)
        push_json(f, event)
        push_json(f, event)
        sounds.expect('help_' + line)
        push_json(f, dict(t='phone_voice', id=seq, line='stop'))
    sounds.expect()


def test_standby_prompts(f, sounds, card, empty):
    """Only a current call or text prompt can authorize a standby action."""
    socket_before, streams, polls = f.ws_connection, f.streams, len(f.polls)
    assert not f.events
    offer = dict(t='status', batch_input=True, ws=True, standby_notices=True,
                 game_hooked=True, viewer=False, phone_visible=False)
    stop = threading.Event()
    paused = threading.Event()
    lock = threading.Lock()

    def update(id_, phase, name='Marina', notice=None, revision=1):
        with lock:
            offer.update(phone_call=dict(id=id_, revision=revision, phase=phase, name=name, remaining_ms=1600),
                         phone_offer=None, notice=notice)
            push_json(f, offer)

    def text(id_, seconds, revision=1, call=None, notice=None):
        with lock:
            offer.update(phone_offer=dict(id=id_, revision=revision, app='TRAP', name='María',
                                          body='Meet at the marina?', seconds=seconds, remaining_ms=1300),
                         phone_call=call, notice=notice)
            push_json(f, offer)

    def renew():
        while not stop.wait(.45):
            with lock:
                if not paused.is_set():
                    push_json(f, offer)

    def controls(phase, name='Marina', landscape=False, message=None):
        ui = {}

        def ready():
            nonlocal ui
            ui = views()
            return (ui.get('callPhase', {}).get('text') == phase
                    and ui.get('callName', {}).get('text') == name)

        wait_for(ready)
        width, height = (2160, 1080) if landscape else (1080, 2160)
        expected = {'callHangup'} if phase == 'Connected' else {'callAnswer', 'callDecline'}
        assert {'callAnswer', 'callDecline', 'callHangup'} & ui.keys() == expected, ui.keys()
        assert not {'offerCard', 'handle', 'status'} & ui.keys()
        if message is None:
            assert 'noticeCard' not in ui
        else:
            check_call_message(ui, message)
        for key in expected | {'callCard', 'callName', 'callPhase'}:
            x, y, right, bottom = map(int, re.findall(r'-?\d+', ui[key].get('bounds')))
            assert 0 <= x < right <= width and 0 <= y < bottom <= height, (key, ui[key].attrib)
        return ui

    def text_controls(seconds, landscape=False):
        ui = {}

        def ready():
            nonlocal ui
            ui = views()
            return ui.get('offerTime', {}).get('text') == f'{seconds}s left'

        wait_for(ready)
        width, height = (2160, 1080) if landscape else (1080, 2160)
        assert ui['offerApp'].get('text') == 'TRAP' and ui['offerName'].get('text') == 'María'
        assert ui['offerBody'].get('text') == 'Meet at the marina?'
        # A full prompt owns the controls, including on short landscape screens.
        assert not {'status', 'standbyUnlock'} & ui.keys(), ui.keys()
        assert not {'callCard', 'noticeCard', 'handle'} & ui.keys()
        for key in ('offerCard', 'offerApp', 'offerName', 'offerBody', 'offerTime',
                    'offerDecline', 'offerLater', 'offerAccept'):
            x, y, right, bottom = map(int, re.findall(r'-?\d+', ui[key].get('bounds')))
            assert 0 <= x < right <= width and 0 <= y < bottom <= height, (key, ui[key].attrib)
        return ui

    def sent(id_, action, revision=1, is_text=False):
        wait_for(lambda: f.events)
        time.sleep(.2)
        command = dict(t='phone_offer', offer_id=id_) if is_text else dict(t='phone_call', call_id=id_)
        assert f.events == [('/api/ws', dict(command, revision=revision, action=action))], f.events
        f.events.clear()

    push_json(f, dict(offer, phone_call=dict(id=200, phase='ringing', name='Test', remaining_ms=1600)))
    assert empty(), 'call without a revision armed controls'
    update(200, 'unverified')
    assert empty()
    update(201, 'ringing')
    worker = threading.Thread(target=renew, daemon=True)
    worker.start()
    auto_rotate = shell('settings get system accelerometer_rotation') == '1'
    try:
        buttons = controls('Incoming call')
        capture('standby-answer')
        tap(buttons['callName'])  # Alert chrome must not wake or answer.
        tap(buttons['standbyClock'])  # Keep the call available on a wallpaper tap.
        buttons = controls('Incoming call')
        x, y, right, bottom = map(int, re.findall(r'\d+', buttons['callAnswer'].get('bounds')))
        pos = f'{(x+right)//2} {(y+bottom)//2}'
        shell('input motionevent DOWN ' + pos)
        try:
            update(202, 'ringing', 'Harbor')
            time.sleep(.35)
        finally:
            shell('input motionevent UP ' + pos)
        buttons = controls('Incoming call', 'Harbor')
        assert not f.events, f.events
        # An arriving text must not move or cancel a held Answer. Use
        # the revision at click, even if a heartbeat arrived mid-press.
        sms = dict(id=59, kind='sms', name='Marina', body=JOB_TEXT, remaining_ms=9500)
        shell('input motionevent DOWN ' + pos)
        try:
            update(202, 'ringing', 'Harbor', notice=sms, revision=2)
            time.sleep(.35)
        finally:
            shell('input motionevent UP ' + pos)
        sent(202, 'answer', revision=2)
        update(203, 'connected', 'Harbor', notice=sms, revision=3)
        buttons = controls('Connected', 'Harbor', message=sms)
        hangup = buttons['callHangup'].get('bounds')
        capture('standby-connected')
        tap(buttons['noticeBody'])
        buttons = controls('Connected', 'Harbor')
        assert buttons['callHangup'].get('bounds') == hangup, 'dismissal moved Hang up'
        assert not f.events
        tap(buttons['callHangup'])
        sent(203, 'hangup', revision=3)
        update(203, 'connected', 'Harbor', revision=2)
        wait_for(empty)  # Even repeated stale heartbeats cannot restore the call.
        update(204, 'ringing')
        shell('wm user-rotation lock 1')
        wait_for(lambda: screenshot().size == (2160, 1080))
        buttons = controls('Incoming call', landscape=True)
        capture('standby-answer-wide')
        tap(buttons['callDecline'])
        sent(204, 'decline')
        text(301, 45)
        buttons = text_controls(45, landscape=True)
        capture('standby-offer-wide')
        tap(buttons['offerLater'])
        sent(301, 'later', is_text=True)
        shell('wm user-rotation lock 0')
        wait_for(lambda: screenshot().size == (1080, 2160))
        text(302, 42)
        buttons = text_controls(42)
        capture('standby-offer')
        tap(buttons['offerBody'])
        x, y, right, bottom = map(int, re.findall(r'\d+', buttons['offerAccept'].get('bounds')))
        pos = f'{(x+right)//2} {(y+bottom)//2}'
        # A call overlaps the offer and uses the same numeric ID. The
        # interrupted tap must remain dead when the offer returns.
        shell('input motionevent DOWN ' + pos)
        try:
            text(302, 41, call=dict(id=302, revision=1, name='Marina', phase='ringing', remaining_ms=1400))
            controls('Incoming call')
            text(302, 40, revision=2)
            time.sleep(.35)
        finally:
            shell('input motionevent UP ' + pos)
        buttons = text_controls(40)
        assert not f.events, f.events
        tap(buttons['offerDecline'])
        sent(302, 'decline', 2, is_text=True)
        text(303, 35)
        buttons = text_controls(35)
        shell('input motionevent DOWN ' + pos)
        try:
            text(304, 34)
            time.sleep(.35)
        finally:
            shell('input motionevent UP ' + pos)
        buttons = text_controls(34)
        assert not f.events, f.events
        tap(buttons['offerAccept'])
        sent(304, 'accept', is_text=True)
        text(305, 31, call=dict(id=1, phase='unverified'))
        wait_for(empty)
        text(305, 30, notice=dict(id=62, kind='ring', remaining_ms=5000))
        wait_for(lambda: card('iFruit', 'Ringing…'))
        assert 'offerCard' not in views()
        text(305, 29, revision=2)
        text_controls(29)
        shell('input motionevent DOWN ' + pos)
        try:
            paused.set()
            time.sleep(1.7)
        finally:
            shell('input motionevent UP ' + pos)
        wait_for(empty)
        assert not f.events, f.events
        paused.clear()
        print('Standby offers, three replies, overlapping call, expiry and stale touches passed', flush=True)
        # The text must survive the call's expiry with its original deadline.
        message = dict(id=60, kind='notice', name='Test', body='Meet by the boat.', remaining_ms=10000)
        update(205, 'ringing', 'Harbor', message)
        controls('Incoming call', 'Harbor', message=message)
    finally:
        stop.set()
        worker.join(2)
        shell('wm user-rotation lock 0')
        if auto_rotate:
            shell('wm user-rotation free')
    wait_for(lambda: card('Test', message['body']))
    tap(views()['noticeCard'])
    wait_for(empty)
    push_json(f, dict(offer, phone_call=None))
    assert empty(), 'dismissed message resurfaced after call expiry'
    sounds.expect()
    assert not f.events and f.ws_connection is socket_before and socket_before not in f.ws_closed
    assert f.streams == streams and len(f.polls) == polls and not f.visible
    print('Standby answer, hangup, decline, rotation, held tap, revision, expiry and dismissal passed', flush=True)


# A sender can supply up to 240 bytes. Exercise a job with the destination at the end.
JOB_TEXT = ('Meet me behind the warehouse after the last shift. Bring the blue van, '
            'keep the driveway clear and leave the keys with the night manager. '
            'Collect the envelope and take the service road past the loading docks '
            'to the north marina entrance.')


def preview_height(node):
    _, top, _, bottom = map(int, re.findall(r'-?\d+', node.get('bounds')))
    return bottom - top


def test_waiting_notice(f, sounds):
    """A mod can send a text before the first frame or successful unlock."""
    before = f.upgrades
    f.visible = f.ready = False
    f.viewer = f.standby_notices = True
    tap(views()['status'])
    wait_for(lambda: f.upgrades > before)
    active = f.ws_connection

    def push():
        push_json(f, dict(Fixture.status(f), t='status'))

    def waiting():
        ui = views()
        assert ui['status'].get('text') == 'Waiting for the game…'
        assert not {'handle', 'callCard', 'offerCard', 'liveCard', 'liveCompact'} & ui.keys()
        return ui

    def message(id_, body, seconds):
        f.stow_notice = (time.monotonic() + seconds,
                         dict(id=id_, kind='notice', name='Marina', body=body))
        push()
        ui = waiting()
        assert ui['noticeName'].get('text') == 'Marina' and ui['noticeBody'].get('text') == body
        return ui

    short = message(300, 'Meet me at the pier.', 10)
    long = message(301, JOB_TEXT, 10)
    assert preview_height(long['noticeBody']) > 3 * preview_height(short['noticeBody'])
    for key in ('standbySetup', 'status'):
        assert long[key].get('bounds') == short[key].get('bounds'), key
    # The minute can change the clock's width between snapshots.
    def clock_edges(ui):
        return re.findall(r',([0-9]+)\]', ui['standbyClock'].get('bounds'))
    assert clock_edges(long) == clock_edges(short)
    capture('standby-long-text')
    tap(long['noticeCard'])
    assert current_notice(f), 'long preview expired before dismissal'
    push()
    assert 'noticeCard' not in waiting(), 'duplicate status reopened a dismissed preview'
    message(302, 'The boat is here.', 10)
    assert not f.events and not f.visible and f.upgrades == before + 1 and f.ws_connection is active
    # Keep the second preview valid and delay the recovery poll. Only a
    # disconnect can hide it here, even if the socket reconnects quickly.
    f.delay = 2.5
    try:
        active.shutdown(socket.SHUT_RDWR)
        wait_for(lambda: active in f.ws_closed and f.ws_connection is not active)
        assert 'noticeCard' not in waiting() and current_notice(f)
    finally:
        f.stow_notice = None
        f.delay = 0
    assert not f.events and not f.visible
    f.ready = True
    push()
    wait_for(lambda: f.visible)
    push()
    wait_for(lambda: 'handle' in views())
    sounds.expect()
    assert f.upgrades == before + 2 and not f.bad_auth
    assert [path for path, _ in f.events] == ['/api/unlock'], f.events
    f.events.clear()
    print('First text while loading, dismissal, disconnect and one automatic wake passed', flush=True)


def test_catalog_editor(f, sounds):
    """An incoming message can chime above a draft without activating the game."""
    original_menu = f.menu_touch
    active, streams = f.ws_connection, f.streams

    def push():
        push_json(f, dict(Fixture.status(f), t='status'))

    def page(route):
        f.image = HOME[:2] + b'\xff\xef\x00\x10IFRT1:%08X' % route + HOME[2:]
        f.frame_route = route
        push()
        time.sleep(.55)

    def draft(word):
        tap(views()['stream'])
        wait_for(lambda: 'catalogText' in views())
        editor = views()
        assert editor['catalogText'].get('focused') == 'true'
        assert not {'btnSelect', 'btnBack', 'btnLock', 'phoneText'} & editor.keys()
        assert [(cmd.get('t'), cmd.get('down'), cmd.get('cancel')) for _, cmd in f.events] == [
            ('touch', 1, None), ('touch', 0, 1)], f.events
        f.events.clear()
        shell('input', 'text', word)

    f.events.clear()
    f.menu_touch = True
    f.catalog_search = dict(left=50, top=400, right=950, bottom=600)
    page(49)
    draft('comet')
    f.stow_notice = (time.monotonic() + 10,
                     dict(id=307, kind='notice', name='Marina', body='Meet by the pier'))
    push()
    sounds.send(9600, 'message')
    sounds.expect('message')
    editor = views()
    assert editor['liveBody'].get('text') == 'Meet by the pier'
    assert editor['catalogText'].get('focused') == 'true'
    assert editor['catalogText'].get('text') == 'comet'
    assert int(re.findall(r'\d+', editor['liveCard'].get('bounds'))[3]) <= int(
        re.findall(r'\d+', editor['sheet'].get('bounds'))[1])
    capture('catalog-message')
    push()
    sounds.send(9600, 'message')
    sounds.expect()
    assert not f.events
    tap(editor['catalogApply'])
    wait_for(lambda: 'catalogText' not in views())
    assert f.events == [('/api/ws', dict(t='catalog_search', route_id=49, text='COMET'))], f.events
    f.events.clear()
    f.stow_notice = None
    page(50)
    draft('stale')
    page(51)
    assert 'catalogText' not in views() and not f.events
    draft('cancel')
    tap(views()['catalogCancel'])
    wait_for(lambda: 'sheet' not in views())
    assert not f.events
    draft('reset')
    tap(views()['catalogClear'])
    wait_for(lambda: 'sheet' not in views())
    assert f.events == [('/api/ws', dict(t='catalog_search', route_id=51, text=''))], f.events
    f.events.clear()
    f.catalog_search = None
    f.menu_touch = original_menu
    page(52)
    assert f.streams == streams and f.ws_connection is active
    print('Keyboard message audio, preview, scoped submission, page change, cancel and clear passed', flush=True)


def test_item_preview(f, sounds):
    """A read-only mod card stays separate from both video and game input."""
    active, streams = f.ws_connection, f.streams

    def send(route=0, width=360, ticket=0, directions=0):
        data = b'IFPV1'
        if route:
            image = io.BytesIO()
            Image.new('RGB', (width, 216), '#00bd89').save(image, 'JPEG')
            jpeg = image.getvalue()
            if directions:
                marker = b'\xff\xef\x00\x0cIFBR1' + ticket.to_bytes(4, 'big') + bytes([directions])
                jpeg = jpeg[:2] + marker + jpeg[2:]
            data += route.to_bytes(4, 'big') + jpeg
        size = bytes([len(data)]) if len(data) < 126 else b'\x7e' + len(data).to_bytes(2, 'big')
        active.sendall(b'\x82' + size + data)

    def label():
        return views()['handle'].get('content-desc')

    before = label()
    send(51)
    assert label() == before
    send(52, 361)
    assert label() == before
    send(52)
    wait_for(lambda: label() == 'Preview and phone controls')
    tap(views()['handle'])
    ui = views()
    assert 'previewImage' in ui and ui['previewImage'].get('clickable') == 'false'
    assert ui['btnSelect'].get('enabled') == 'true'
    tap(ui['previewImage'])
    assert 'previewImage' in views() and not f.events
    assert 'previewSteps' not in views()
    send(52, ticket=0, directions=3)
    assert 'previewSteps' not in views()
    send(52, ticket=7, directions=4)
    assert 'previewSteps' not in views()
    send(52, ticket=0xfffffff1, directions=2)
    ui = views()
    assert ui['previewPrevious'].get('enabled') == 'false'
    tap(ui['previewPrevious'])
    assert not f.events
    tap(ui['previewNext'])
    wait_for(lambda: f.events)
    assert f.events == [('/api/ws', dict(t='preview_step', route_id=52, revision=0xfffffff1, action='next'))], f.events
    f.events.clear()
    send(52, ticket=8, directions=3)
    ui = views()
    assert ui['previewPrevious'].get('enabled') == ui['previewNext'].get('enabled') == 'true'
    tap(ui['previewPrevious'])
    wait_for(lambda: f.events)
    assert f.events == [('/api/ws', dict(t='preview_step', route_id=52, revision=8, action='previous'))], f.events
    f.events.clear()
    # A desktop move between DOWN and UP must cancel the entire press,
    # even if the new row has exactly the same enabled directions.
    left, top, right, bottom = map(int, re.findall(r'\d+', ui['previewNext'].get('bounds')))
    x, y = (left + right)//2, (top + bottom)//2
    change = threading.Timer(.35, lambda: send(52, ticket=9, directions=3))
    change.start()
    try:
        shell('input', 'swipe', x, y, x, y, 900)
    finally:
        change.join()
    assert 'previewNext' in views() and not f.events, f.events
    send(52, ticket=10, directions=1)
    assert views()['previewNext'].get('enabled') == 'false'
    send()
    wait_for(lambda: 'previewImage' not in views())
    tap(views()['closeControls'])
    wait_for(lambda: label() == before)
    assert not f.events and f.streams == streams and active is f.ws_connection
    sounds.expect()
    print('Preview route, JPEG bounds, scoped browsing, withdrawal and image input isolation passed', flush=True)


def test_live_notices(f, sounds, card):
    """Alerts must fit around the drawn, route-stamped phone without stealing a gesture."""
    active, streams = f.ws_connection, f.streams
    live_ids = {'liveCard', 'liveName', 'liveBody', 'liveCompact'}
    message = dict(kind='notice', name='Marina', body='By the pier')

    def push():
        push_json(f, dict(Fixture.status(f), t='status'))

    def show(id_, seconds=10, **values):
        f.stow_notice = (time.monotonic() + seconds, dict(message, id=id_, **values))
        push()

    def bounds(node):
        return tuple(map(int, re.findall(r'-?\d+', node.get('bounds'))))

    def compact(ui, body):
        if 'liveCompact' not in ui:
            return False
        mini = ui['liveCompact']
        assert 'Marina' in mini.get('text') and body in mini.get('text'), mini.attrib
        assert mini.get('clickable') == 'false' and 'liveCard' not in ui
        assert bounds(ui['handle']) == handle
        x, y, right, bottom = bounds(mini)
        assert handle[0] <= x < right <= handle[2] and handle[1] <= y < bottom <= handle[3]
        return True

    def expanded(ui, body, limit):
        assert ui['liveName'].get('text') == 'Marina' and ui['liveBody'].get('text') == body
        for key in ('liveCard', 'liveName', 'liveBody'):
            x, y, right, bottom = bounds(ui[key])
            assert 0 <= x < right <= 1080 and 0 <= y < bottom <= limit, (key, ui[key].attrib)
            assert ui[key].get('clickable') == 'false'

    def check_touch():
        wait_for(lambda: len(f.events) >= 2)
        assert [(path, cmd.get('t'), cmd.get('down'), cmd.get('route_id')) for path, cmd in f.events] == [
            ('/api/ws', 'touch', 1, 52), ('/api/ws', 'touch', 0, 52)], f.events
        assert all('cancel' not in cmd and cmd['x'] == .5 and cmd['y'] == .4 for _, cmd in f.events)
        f.events.clear()

    initial = views()
    handle = bounds(initial['handle'])
    tap(initial['handle'])
    baseline = views()
    tap(baseline['closeControls'])
    wait_for(lambda: 'sheet' not in views())
    assert not f.events
    show(201)
    wait_for(lambda: compact(views(), message['body']))
    capture('live-compact')
    tap(views()['liveCompact'])
    sheet = views()
    expanded(sheet, message['body'], bounds(sheet['sheet'])[1])
    for key in ('sheet', 'btnSelect', 'btnBack', 'btnLock', 'closeControls'):
        assert bounds(sheet[key]) == bounds(baseline[key])
        assert sheet[key].get('enabled') == 'true'
    capture('live-controls')
    # A maximum-length, unbroken payload forces more than six lines
    # even with the standard AVD's relatively wide screen.
    wide = 'MW' * 120
    show(211, body=wide)
    longer = views()
    expanded(longer, wide, bounds(longer['sheet'])[1])
    assert preview_height(longer['liveBody']) > 6 * preview_height(sheet['liveBody'])
    assert bounds(longer['sheet']) == bounds(sheet['sheet'])
    capture('live-controls-long-text')
    tap(longer['closeControls'])
    wait_for(lambda: 'sheet' not in views())
    assert not f.events

    # A message-only push while the finger is down keeps the same touch recipient.
    shell('input motionevent DOWN 540 864')
    try:
        wait_for(lambda: len(f.events) >= 1)
        show(202, 4, body='On my way')
        time.sleep(.18)
    finally:
        shell('input motionevent UP 540 864')
    check_touch()
    assert compact(views(), 'On my way')
    push()
    wait_for(lambda: not live_ids.intersection(views()), timeout=5)
    assert bounds(views()['handle']) == handle

    try:
        shell('wm size 1080x2520')
        wait_for(lambda: bounds(views()['handle'])[3] == 2520)
        tall = views()
        long_body = 'See you at the pier in five.'
        show(203, body=long_body)
        wait_for(lambda: 'liveBody' in views())
        banner = views()
        expanded(banner, long_body, 180)
        assert 'liveCompact' not in banner and bounds(banner['handle']) == bounds(tall['handle'])
        # Check the camera position reported by the actual AVD. System
        # images can use different cutout shapes or have no camera hole.
        camera = re.search(r'boundingRect=\{Bounds=\[Rect\([^)]+\), Rect\((\d+), 0 - (\d+), (\d+)\)',
                           shell('dumpsys display'))
        if camera:
            left, right, bottom = map(int, camera.groups())
            for key in ('liveName', 'liveBody'):
                x, y, end, _ = bounds(banner[key])
                assert y >= bottom or end <= left or x >= right, (key, bounds(banner[key]))
        capture('live-margin')
        tap(banner['liveBody'])  # Outside the game rectangle.
        assert 'liveCard' in views() and not f.events
        shell('input tap 540 1044')  # (1044 - 180) / 2160 == .4
        check_touch()
    finally:
        shell('wm size 1080x2160')
    wait_for(lambda: bounds(views()['handle']) == handle)
    show(204, kind='call', body='')
    assert not live_ids.intersection(views())
    f.live_prompt = dict(phone_call=dict(id=501, revision=1, phase='connected',
                                         name='Test', remaining_ms=1600))
    show(205)
    assert not (live_ids | {'callCard'}).intersection(views())
    f.live_prompt = dict(phone_offer=dict(id=502, revision=1, app='TRAP', name='Test',
                                          body='Meet?', seconds=30, remaining_ms=1300))
    show(206)
    assert not (live_ids | {'offerCard'}).intersection(views())
    f.live_prompt = {}
    f.view_only = True
    show(207)
    wait_for(lambda: 'View only' in views()['handle'].get('content-desc'))
    assert not live_ids.intersection(views())
    f.view_only, f.camera = False, True
    show(208)
    wait_for(lambda: 'camPhoto' in views())
    assert not live_ids.intersection(views())
    f.camera = False
    show(209)
    wait_for(lambda: compact(views(), message['body']))
    assert f.streams == streams and f.ws_connection is active and not f.events, f.events
    f.paused = True
    try:
        time.sleep(2.4)
        paused = views()
        assert 'standbySetup' in paused and not (live_ids | {'noticeCard'}).intersection(paused)
    finally:
        f.paused = False
    wait_for(lambda: 'handle' in views())
    streams = f.streams  # A stalled video socket can legitimately reconnect.
    assert f.ws_connection is active and not f.events, f.events
    sounds.expect()

    # Stow while the alert is still live. Dismissing its standby copy must
    # also silence both the first wake poll and subsequent duplicate pushes.
    show(210)
    wait_for(lambda: compact(views(), message['body']))
    f.visible = False
    push()
    standby = {}
    wait_for(lambda: card('Marina', message['body'], standby))
    assert not live_ids.intersection(standby) and f.streams == streams
    tap(standby['noticeCard'])
    wait_for(lambda: 'noticeCard' not in views())
    f.visible = True
    tap(standby['status'])
    wait_for(lambda: 'handle' in views())
    assert current_notice(f), 'alert expired before the same-ID wake test'
    push()
    assert not (live_ids | {'noticeCard'}).intersection(views())
    f.stow_notice = None
    push()
    assert f.streams == streams + 1 and f.ws_connection is active and active not in f.ws_closed
    sounds.expect()
    assert not f.events, f.events
    print('Live message layout, touch route, expiry, exclusions and silent handoff passed', flush=True)


def check_call_message(ui, message):
    assert ui.get('noticeName', {}).get('text') == message['name'], ui.keys()
    assert ui['noticeBody'].get('text') == message['body']
    def edges(key):
        return list(map(int, re.findall(r'-?\d+', ui[key].get('bounds'))))
    assert edges('callCard')[3] < edges('noticeCard')[1], 'text covers call buttons'
    assert edges('noticeCard')[3] < edges('standbySetup')[1], 'text covers setup'


def test_live_call_handoff(f):
    """Yield video only after a fresh read. No stow, key, or automatic answer."""
    active, streams = f.ws_connection, f.streams
    f.events.clear()
    f.touch = False
    f.view_only = f.viewer = f.visible = f.standby_notices = True
    f.frame_route = 77
    f.image = HOME[:2] + b'\xff\xef\x00\x10IFRT1:0000004D' + HOME[2:]
    f.live_prompt = {}
    before = len(f.polls)
    push_json(f, dict(Fixture.status(f), t='status', call_handoff=True))
    wait_for(lambda: len(f.polls) > before)
    assert 'handle' in views(), 'obsolete call interrupted the stream'
    f.live_prompt = dict(call_handoff=True)
    push_json(f, dict(Fixture.status(f), t='status'))
    wait_for(lambda: views().get('status', {}).get('text') == 'Slide to unlock')
    assert 'callAnswer' not in views(), 'handoff hint granted call buttons'
    assert active not in f.ws_closed and f.ws_connection is active
    f.viewer = False
    f.live_prompt = {}
    stop = threading.Event()
    message = dict(id=523, kind='notice', name='Harbor', body='Meet me at the dock.', remaining_ms=9500)

    def heartbeat():
        for revision in range(1, 101):
            call = dict(id=522, name='Marina', phase='ringing', revision=revision, remaining_ms=1300)
            push_json(f, dict(Fixture.status(f), t='status', phone_call=call))
            if stop.wait(.3):
                return

    worker = threading.Thread(target=heartbeat)
    worker.start()
    try:
        wait_for(lambda: 'callAnswer' in views())
        before = views()
        f.live_prompt = dict(notice=message)
        time.sleep(.4)
        during = views()
        check_call_message(during, message)
        capture('call-and-message')
        tap(during['noticeCard'])
        after = views()
        assert 'noticeCard' not in after
        for key in ('callAnswer', 'callDecline', 'callCard'):
            assert before[key].get('bounds') == during[key].get('bounds') == after[key].get('bounds')
        f.live_prompt = dict(notice=dict(id=524, kind='ring', remaining_ms=5000))
        time.sleep(.4)
        assert 'noticeCard' not in views(), 'extra ringing preview over a call'
    finally:
        stop.set()
        worker.join()
    f.live_prompt = {}
    push_json(f, dict(Fixture.status(f), t='status'))
    wait_for(lambda: 'callCard' not in views())
    assert f.ws_connection is active and active not in f.ws_closed
    assert f.visible and f.streams == streams and not f.events, f.events
    print('Live call handoff, stale hint, separate prompt and withdrawal passed', flush=True)

    # Resume manually after an unconfirmed withdrawal. A second interruption
    # with a confirmed end should restore the picture on this same socket.
    f.viewer, f.view_only = True, False
    tap(views()['status'])
    wait_for(lambda: 'handle' in views())
    assert f.streams == streams + 1
    f.live_prompt = dict(call_handoff=True)
    f.view_only = True
    before = len(f.polls)
    push_json(f, dict(Fixture.status(f), t='status'))
    wait_for(lambda: len(f.polls) > before)
    time.sleep(.45)
    f.viewer = False
    f.live_prompt = dict(notice=dict(message, id=526))
    for revision in range(1, 5):
        call = dict(id=525, name='Marina', phase='connected', revision=revision, remaining_ms=1300)
        push_json(f, dict(Fixture.status(f), t='status', phone_call=call))
        time.sleep(.25)
    f.view_only = False
    f.frame_route = 78
    f.image = HOME[:2] + b'\xff\xef\x00\x10IFRT1:0000004E' + HOME[2:]
    push_json(f, dict(Fixture.status(f), t='status', ended_call_id=525))
    wait_for(lambda: f.streams == streams + 2)
    f.viewer = True
    push_json(f, dict(Fixture.status(f), t='status'))
    wait_for(lambda: 'handle' in views())
    ui = views()
    assert 'liveCompact' in ui or 'liveBody' in ui, 'return dismissed a current text'
    f.live_prompt = {}
    assert f.ws_connection is active and active not in f.ws_closed
    assert not f.events, f.events
    print('Confirmed call end restored only video, no wake or input', flush=True)


def test_standby_notices(f, launch, sounds):
    def push(notice):
        status = dict(t='status', ok=True, game_hooked=True, batch_input=True,
                      phone_visible=f.visible, viewer=f.visible, ws=True,
                      standby_notices=True, notice=notice)
        push_json(f, status)

    def card(name, body, found=None):
        ui = views()
        # A text can already be visible beneath a call. Wait for the
        # call to expire before checking the standalone standby layout.
        if 'callCard' in ui:
            return False
        if ui.get('noticeName', {}).get('text') != name or ui.get('noticeBody', {}).get('text') != body:
            return False
        assert ui['status'].get('text') == 'Slide to unlock' and 'handle' not in ui
        for key in ('noticeCard', 'noticeName', 'noticeBody'):
            x, y, right, bottom = map(int, re.findall(r'-?\d+', ui[key].get('bounds')))
            assert 0 <= x < right <= 1080 and 0 <= y < bottom <= 2160, (key, ui[key].attrib)
        if found is not None:
            found.update(ui)
        return True

    def empty():
        ui = views()
        return (ui.get('status', {}).get('text') == 'Slide to unlock'
                and not {'noticeName', 'noticeBody', 'noticeCard', 'callCard', 'offerCard', 'handle'} & ui.keys())

    # Reopen against a capable host, initially waiting on the game.
    f.frame_route = 48
    f.image = HOME[:2] + b'\xff\xef\x00\x10IFRT1:00000030' + HOME[2:]
    test_waiting_notice(f, sounds)
    test_catalog_editor(f, sounds)
    test_item_preview(f, sounds)
    test_live_notices(f, sounds, card)
    f.image, f.frame_route = HOME, None
    notice = dict(id=1, kind='notice', name='Test', body='Meet me at the marina', remaining_ms=10000)
    push(notice)
    live = views()
    assert 'handle' in live and 'noticeCard' not in live
    sounds.expect()  # No sound from a notice snapshot or a local tap.
    for value in (0, -1, 2147483648, 1.0, '1', None):
        sounds.send(value, 'move')
    test_operator_lines(f, sounds)
    sounds.send(1, 'custom.ogg')
    sounds.send(1, 'move')
    sounds.send(1, 'move')
    sounds.expect('move')
    for seq, cue in enumerate(('select', 'back', 'message', 'ring', 'end'), 2):
        sounds.send(seq, cue)
        sounds.expect(cue)
    # The title can send Select/Back and a line effect in the same tick.
    for i, cue in enumerate(OUTGOING_CUES):
        click = 'back' if cue == 'hangup' else 'select'
        sounds.send(1100 + 2*i, click)
        sounds.send(1101 + 2*i, cue)
        sounds.send(1101 + 2*i, cue)
        sounds.expect(click, cue)
    # Stall the final byte well beyond the playback budget, but short of
    # the socket timeout. The next fresh frame must still play normally.
    delayed = b'{"t":"phone_sound","id":90,"cue":"ring"}'
    active = f.ws_connection
    active.sendall(bytes([0x81, len(delayed)]) + delayed[:-1])
    time.sleep(.75)
    active.sendall(delayed[-1:])
    sounds.send(90, 'ring')
    sounds.send(91, 'message')
    sounds.expect('message')
    assert f.ws_connection is active
    print('Live phone sounds, invalid events, stalls and duplicates passed', flush=True)

    # A retired touch refreshes state, never retries as a new command.
    polls = len(f.polls)
    f.events.clear()
    started = time.monotonic()
    for _ in range(12):
        push_json(f, dict(t='error', command='touch', error='stale_route'))
        time.sleep(.05)
    assert len(f.polls) > polls and f.polls[polls] - started < .4
    time.sleep(.25)  # Let the last coalesced refresh finish.
    assert not f.events
    active, streams, polls = f.ws_connection, f.streams, len(f.polls)
    f.events.clear()
    # Both the closing push and the confirming HTTP read carry the same
    # quiet alert. There is no follow-up push to rescue a missed handoff.
    quiet = dict(id=101, kind='notice', name='Marina', body='Quiet at the marina.')
    f.stow_notice = (time.monotonic() + 4, quiet)
    f.visible = False
    push(current_notice(f))
    wait_for(lambda: len(f.polls) > polls)
    wait_for(lambda: card(quiet['name'], quiet['body']))
    sounds.expect()
    wait_for(empty, timeout=5)
    f.stow_notice = None
    assert active not in f.ws_closed and f.ws_connection is active
    assert f.streams == streams and not f.events
    print('Quiet preview appeared and expired across live-to-standby handoff', flush=True)
    standby, polls, upgrades = f.ws_connection, len(f.polls), f.upgrades
    assert empty()
    sounds.send(6, 'end')  # Duplicate from live mode.
    push_json(f, dict(t='phone_voice', id=1810, line='busy', volume=30))
    for seq, cue in enumerate(('move', 'select', 'back'), 7):
        sounds.send(seq, cue)
    for seq, cue in enumerate(OUTGOING_CUES, 1200):
        sounds.send(seq, cue)
    sounds.send(10, 'message')
    sounds.send(10, 'message')
    sounds.expect('message')
    push(notice)
    wait_for(lambda: card('Test', notice['body']))
    capture('standby-notice')
    push(notice)
    tap(views()['noticeCard'])
    wait_for(empty)
    push(notice)
    assert empty(), 'dismissed notice reopened on duplicate status'
    assert f.upgrades == upgrades and standby not in f.ws_closed

    call = dict(id=2, kind='call', name='Marina', body='', remaining_ms=10000)
    push(call)
    wait_for(lambda: card('Marina', 'Incoming call'))
    sounds.send(11, 'ring')
    sounds.expect('ring')
    capture('standby-call')
    push(None)
    sounds.send(12, 'end')
    sounds.expect('end')
    wait_for(empty)
    # An observed ringtone is not proof of direction or caller. Its status
    # must never play a second effect, steal input or wake the viewer.
    push(dict(call, id=21, kind='ring', name='', body=''))
    wait_for(lambda: card('iFruit', 'Ringing…'))
    push(None)
    wait_for(empty)
    sounds.expect()
    assert f.streams == streams and not f.events
    test_standby_prompts(f, sounds, card, empty)
    push(dict(notice, id=3, remaining_ms=4500))
    wait_for(lambda: card('Test', notice['body']))
    # A delayed snapshot with the same id must not extend the local deadline.
    push(dict(notice, id=3))
    wait_for(empty, timeout=5)

    # A dropped connection hides the card. Its current snapshot can restore
    # an ongoing call silently, unless the user actually dismissed the card.
    started = time.monotonic()
    push(dict(call, id=4))
    wait_for(lambda: card('Marina', 'Incoming call'))
    standby.shutdown(socket.SHUT_RDWR)
    wait_for(empty)
    wait_for(lambda: f.ws_connection is not standby)
    restored_card = {}
    push(dict(call, id=4))
    wait_for(lambda: card('Marina', 'Incoming call', restored_card))
    # The restored call keeps its original ten-second deadline. Reuse the
    # verified bounds so a second UI dump cannot delay the tap until expiry.
    assert time.monotonic() - started < 9.8, 'restored preview too close to expiry to tap'
    tap(restored_card['noticeCard'])
    sounds.expect()
    wait_for(empty)
    restored = f.ws_connection
    restored.shutdown(socket.SHUT_RDWR)
    wait_for(lambda: f.ws_connection is not restored)
    push(dict(call, id=4))
    assert empty(), 'dismissed call reopened after reconnect'
    sounds.expect()
    reconnected = f.ws_connection
    push(dict(notice, id=5))
    wait_for(lambda: card('Test', notice['body']))
    sounds.send(12, 'end')
    sounds.expect()
    shell('input keyevent HOME')
    wait_for(lambda: reconnected in f.ws_closed)
    sounds.expect()
    assert f.ws_connection is reconnected, 'sound socket reopened in background'
    shell(*launch)
    wait_for(empty)
    wait_for(lambda: f.ws_connection is not reconnected)
    sounds.expect()
    sounds.send(13, 'message')
    sounds.expect('message')
    assert len(f.polls) == polls and f.streams == streams, 'standby restarted polling or video'
    assert not f.events and not f.visible and not f.bad_auth, f.events
    print('Standby notices, local dismissal, expiry, disconnect and pause passed', flush=True)

    # Delay the first HTTP poll on wake. An alert during that request must
    # play exactly once, while navigation stays quiet until live handoff.
    active, before = f.ws_connection, f.upgrades
    f.delay = .9
    f.visible = True
    try:
        tap(views()['status'])
        wait_for(lambda: len(f.polls) > polls)
        sounds.send(92, 'ring')
        sounds.send(93, 'move')
        sounds.expect('ring')
    finally:
        f.delay = 0
    wait_for(lambda: 'handle' in views())
    sounds.send(92, 'ring')
    sounds.send(94, 'move')
    sounds.expect('move')
    f.visible = False
    push(None)
    sounds.send(95, 'message')
    wait_for(empty)
    sounds.send(95, 'message')
    sounds.expect('message')
    assert active not in f.ws_closed and f.ws_connection is active and f.upgrades == before
    assert not f.events, f.events
    print('Foreground wake and stow kept one socket and delivered each alert once', flush=True)

    def toggle(enabled):
        tap(views()['standbySetup'])
        wait_for(lambda: 'hostInput' in views())
        # Bring both the checkbox and Save into the 1080x2160 viewport.
        shell('input swipe 530 1720 530 960 500')
        setup = views()
        assert setup['chkSounds'].get('checked') == str(not enabled).lower()
        assert setup['chkHaptics'].get('checked') == 'true'
        tap(setup['chkSounds'])
        before = f.upgrades
        f.visible = True
        tap(setup['connectBtn'])
        wait_for(lambda: f.upgrades > before)
        wait_for(lambda: 'handle' in views())

    toggle(False)
    sounds.send(14, 'message')
    sounds.send(15, 'move')
    for seq, cue in enumerate(OUTGOING_CUES, 1300):
        sounds.send(seq, cue)
    sounds.expect()
    active = f.ws_connection
    f.visible = False
    push(None)
    wait_for(empty)
    assert active not in f.ws_closed and f.ws_connection is active
    sounds.send(16, 'ring')
    sounds.expect()
    toggle(True)
    sounds.send(16, 'ring')
    for seq, cue in enumerate(OUTGOING_CUES, 1300):
        sounds.send(seq, cue)  # Muted IDs must remain consumed.
    sounds.send(17, 'back')
    sounds.expect('back')
    print('Standby alerts, pause, reconnect and independent phone sound preference passed', flush=True)
    test_live_call_handoff(f)


def test_relay(f, scratch, exercise, check_log=None, *, apk_path=None):
    """Run the complete device suite through the actual native proxy."""
    native = ROOT / 'pengvin/ifruit-companion/native'
    binary = scratch / 'relay'
    config = scratch / 'test.json'
    config.write_text('{"token":"fixture-0123456789","pin":"1234"}')
    subprocess.run(['go', 'build', '-o', binary, '.'], cwd=native, check=True)
    with subprocess.Popen([binary, '--managed', '--config', config, '--address', '127.0.0.1',
                           '--port', '0', '--desktop-port', '0', '--vodka-port', str(f.server_port)],
                          env=dict(os.environ, IFRUIT_NO_BROWSER='1'), stdin=subprocess.PIPE,
                          stderr=subprocess.PIPE, text=True) as helper:
        try:
            line = helper.stderr.readline()
            desktop, phone = re.findall(r'127[.]0[.]0[.]1:([0-9]+)', line)
            local = 'http://127.0.0.1:' + desktop
            request = urllib.request.Request(local + '/qr', method='POST',
                                             headers={'Origin': local, 'X-iFruit-Setup': '1'})
            with urllib.request.urlopen(request, timeout=5) as res:
                png = res.read()
            url = subprocess.check_output(['zbarimg', '-q', '--raw', '-'], input=png).decode().strip()
            assert url.startswith('http://127.0.0.1:' + phone + '/setup#')
            assert 'fixture' not in url and '1234&' not in url
            apk = scratch / 'iFruitCompanion.apk'
            with urllib.request.urlopen(url.split('/setup#')[0] + '/iFruitCompanion.apk', timeout=5) as res:
                assert res.headers.get_content_type() == 'application/vnd.android.package-archive'
                apk.write_bytes(res.read())
            assert apk.read_bytes() == (native / 'assets' / apk.name).read_bytes()
            if apk_path is not None:
                apk = apk_path
            elif os.getenv('IFRUIT_TEST_BUNDLED_APK') != '1':
                apk = ROOT / 'android/iFruitCompanion.apk'
            exercise(f, phone, url.split('#')[1], local, apk)
        finally:
            helper.stdin.close()
            helper.wait(timeout=5)
            assert helper.returncode == 0, helper.stderr.read()[-500:]
        if check_log:
            check_log(helper.stderr.read())


def dialog_item(label):
    def find():
        dump = shell('uiautomator dump /data/local/tmp/dialog.xml >/dev/null 2>&1 && cat /data/local/tmp/dialog.xml || true')
        if not dump:
            return False
        for node in ET.fromstring(dump).iter('node'):
            if node.get('package') == APP and node.get('text', '').lower() == label.lower():
                tap(node)
                return True
        return False
    wait_for(find, timeout=10)


def pair_standby(f, local, apk, *, grant_notifications=False):
    """Install the signed test APK and pair it through the loopback TLS relay."""
    adb('install', '--no-incremental', apk)
    if grant_notifications:
        shell('pm grant', APP, 'android.permission.POST_NOTIFICATIONS')
    f.ws = f.drive_dashboard = f.viewer = True
    request = urllib.request.Request(local + '/secure-qr', method='POST',
                                     headers={'Origin': local, 'X-iFruit-Setup': '1'})
    with urllib.request.urlopen(request, timeout=5) as response:
        link = subprocess.check_output(['zbarimg', '-q', '--raw', '-'], input=response.read()).decode().strip()
    host = urllib.parse.urlsplit(urllib.parse.parse_qs(urllib.parse.urlsplit(link).query)['host'][0])
    assert host.scheme == 'https' and host.hostname == '127.0.0.1'
    endpoint = f'tcp:{host.port}'
    adb('reverse', endpoint, endpoint)
    shell('am start -W -a android.intent.action.VIEW -c android.intent.category.BROWSABLE -d', shlex.quote(link))
    # At first boot the setup form can move as Android applies system insets.
    # Wait for the proposal and stable bounds, then confirm exactly once.
    previous = None
    def ready():
        nonlocal previous
        button = views().get('connectBtn')
        if button is None or button.get('enabled') != 'true' or button.get('text') != 'Pair this phone':
            previous = None
            return False
        stable = previous == button.get('bounds')
        previous = button.get('bounds')
        if stable:
            tap(button)
        return stable
    wait_for(ready, timeout=15)
    wait_for(lambda: f.upgrades and 'handle' in views(), timeout=20)
    f.visible = f.viewer = False


def test_app(f, port, code, local, apk):
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm size 1080x2520')
    shell('wm dismiss-keyguard')
    previous = os.environ.get('IFRUIT_UPGRADE_FROM')
    adb('install', '--no-incremental', '-r', previous or apk)
    adb('reverse', 'tcp:' + port, 'tcp:' + port)
    launch = ['am', 'start', '-W', '-n', APP + '/.MainActivity']
    address = 'http://127.0.0.1:' + port

    def propose(token):
        shell(*launch, '--es', 'host', address, '--es', 'token', token, '--es', 'pin', '1234')

    propose('fixture-0123456789')
    assert not f.polls and not f.bad_auth
    capture('manual')
    link = 'ifruit://pair?host=' + urllib.parse.quote(address, safe='') + '&code=' + code
    shell('am', 'start', '-W', '-a', 'android.intent.action.VIEW',
          '-c', 'android.intent.category.BROWSABLE', '-d', "'" + link + "'")
    # Force a resource relaunch like the device overlay applied late on first boot.
    # Draft credentials must survive it without saving a pairing or auto-connecting.
    shell('settings put system font_scale 1.05')
    time.sleep(1)
    proposal = views()
    assert proposal['hostInput'].get('text') == address, proposal['hostInput'].get('text')
    assert 'connectBtn' in proposal and not f.polls and not f.bad_auth, 'unconfirmed pairing'
    assert proposal['connectBtn'].get('text', '').lower() == 'pair this phone'
    assert 'manualSetup' in proposal
    assert not {'manualHint', 'portHint', 'tokenInput', 'pinInput', 'chkLegacy'} & proposal.keys()
    capture('setup')
    with urllib.request.urlopen(local + '/state', timeout=3) as state:
        assert not json.load(state)['paired'], 'ticket redeemed before confirmation'
    # The first-boot overlay can still move the form after the font change.
    # Re-read its coordinates and tap only once on a stable layout.
    for _ in range(4):
        current = views()
        if current['connectBtn'].get('bounds') == proposal['connectBtn'].get('bounds'):
            break
        proposal = current
    else:
        raise AssertionError('pairing layout did not settle')
    assert not f.polls and current['hostInput'].get('text') == address
    tap(current['connectBtn'])
    try:
        wait_for(lambda: len(f.polls) >= 3)
    except AssertionError:
        capture('pairing-timeout')
        raise
    assert 'handle' in views()
    with urllib.request.urlopen(local + '/state', timeout=3) as state:
        assert json.load(state)['paired']
    print('Native QR redemption and explicit confirmation passed', flush=True)
    print('Pairing confirmation and header authentication passed', flush=True)
    if previous:
        shell('am', 'force-stop', APP)
        adb('install', '--no-incremental', '-r', apk)
        f.polls.clear()
        shell(*launch)
        wait_for(lambda: len(f.polls) >= 3)
        assert 'handle' in views() and not f.bad_auth, 'pairing lost during upgrade'
        print('Signed upgrade preserved pairing', flush=True)

    shell('wm size 1080x2520')
    time.sleep(.6)
    home = screenshot()
    assert home.size == (1080, 2520)
    capture('home')
    f.image = LIGHT
    wait_for(lambda: screenshot().getpixel((540, 220))[0] > 200)
    light = screenshot()
    # Check each edge separately. No static artwork or upside-down copy.
    for edge, step in ((180, -1), (2339, 1)):
        for screen in (home, light):
            def colour(y):
                return screen.crop((30, y, 100, y+1)).resize((1, 1)).getpixel((0, 0))[:3]
            assert max(abs(a-b) for a,b in zip(colour(edge+2*step), colour(edge-2*step))) < 35
        y = edge + step * 56
        region = (35, y, 1045, y+10)
        assert ImageChops.difference(home.crop(region), light.crop(region)).getbbox(), 'static margin'
    pages = [(name, ROOT / f'docs/images/screenshot-pengvin-{name}.jpg')
             for name in ('news-story', 'buckme')]
    if replay := os.getenv('IFRUIT_REPLAY_DIR'):
        for port in ('pengvin', 'vodka'):
            for page in ('buckme', 'news', 'comments'):
                name = f'{port}-{page}'
                pages.append((name, Path(replay) / f'{name}.jpg'))
    menus = [('menu', LIGHT)]
    if mirror := os.getenv('IFRUIT_PHONE_APP_REPLAY'):
        folder = Path(mirror)
        pages.extend((name, folder / f'{name}.jpg') for name in ('pattern', 'turned', 'folder')
                     if (folder / f'{name}.jpg').is_file())
        menus = []
        for name, latest in (('vice', 'inVice.jpg'), ('contractor', 'inCon.jpg')):
            path = folder / latest
            menus.append((name, (path if path.is_file() else folder / f'{name}.jpg').read_bytes()))
    for name, path in pages:
        show_page(f, name, path.read_bytes())
    f.image = HOME
    shell('input tap 120 50')
    shell('input tap 900 2440')
    shell('input tap 540 1260')
    wait_for(lambda: len(f.events) >= 2)
    assert [e[1]['down'] for e in f.events] == ['1', '0']
    assert all(float(e[1]['x']) == float(e[1]['y']) == .5 for e in f.events)
    shell('input tap 540 2460')
    assert 'Touch the screen directly' in views()['gestureHint'].get('text')
    capture('controls')
    f.touch = False
    time.sleep(.8)
    assert 'Hold for X' in views()['gestureHint'].get('text')
    # A managed app can show arbitrary artwork. Even a perfect copy of the
    # home grid must receive only a single Select for a tap anywhere.
    f.events.clear()
    f.managed_app = True
    before = len(f.polls)
    wait_for(lambda: len(f.polls) >= before + 2)
    sheet = views()
    assert 'Swipe to move' in sheet['gestureHint'].get('text')
    assert not {'btnAction', 'btnY', 'btnLb', 'btnRb', 'btnLock'} & sheet.keys()
    assert all(sheet[key].get('enabled') == 'true' for key in ('btnBack', 'btnSelect', 'btnSetup'))
    capture('managed-controls')
    tap(sheet['btnBack'])
    wait_for(lambda: len(f.events) >= 1)
    shell('input swipe 540 1260 540 1260 550')
    shell('input tap 108 288')
    wait_for(lambda: len(f.events) >= 2)
    shell('input swipe 540 1260 750 1260 300')
    wait_for(lambda: len(f.events) >= 3)
    shell('input tap 540 2460')
    assert [(path, a.get('btn')) for path, a in f.events[:2]] == [
        ('/api/input', 'B'), ('/api/input', 'A')], f.events
    assert all(p == '/api/input' and a.get('btn') == 'RIGHT' for p, a in f.events[2:]), f.events
    assert all(a.get('route_id') == '4294967295' for _, a in f.events), f.events
    f.managed_app = False
    print('Managed app controls, hold suppression and grid bypass passed', flush=True)
    f.view_only = True
    time.sleep(.8)
    sheet = views()
    assert 'View only' in sheet['gestureHint'].get('text')
    assert sheet['btnSelect'].get('enabled') == sheet['btnLock'].get('enabled') == 'false'
    f.events.clear()
    tap(sheet['btnSelect'])
    shell('input keyevent 4')
    if mirror and (folder / 'pattern.jpg').is_file():
        f.image = (folder / 'pattern.jpg').read_bytes()
    time.sleep(.5)
    assert 'View only' in views()['handle'].get('content-desc', '')
    capture('view-only')
    shell('input tap 540 1260')
    shell('input swipe 500 900 500 1200 300')
    time.sleep(.5)
    assert not f.events, 'view-only gesture reached the title'
    print('View-only sheet and input suppression passed', flush=True)
    test_menu_touch(f, launch, menus)
    test_frame_handoff(f, menus)
    print('Display fit, margin hit testing and mode-specific controls passed', flush=True)

    f.events.clear()
    drag = subprocess.Popen([ADB, '-s', SERIAL, 'shell', 'input swipe 500 900 550 1200 3200'])
    wait_for(lambda: len(f.events) >= 1)
    f.paused = True
    assert drag.wait(timeout=6) == 0
    ups = [e for path, e in f.events if path == '/api/touch' and e['down'] == '0']
    assert len(ups) == 1 and ups[0].get('cancel') == '1', 'missing or duplicate stall cancellation'
    f.paused = False
    f.camera = True
    time.sleep(1)
    assert 'camPhoto' in views()
    f.events.clear()
    shell('input swipe 80 60 800 60 250')
    assert not any(abs(float(args['dx'])) > 2 for path, args in f.events if path == '/api/look')
    shell('input swipe 80 600 800 600 250')
    wait_for(lambda: any(abs(float(a['dx'])) > 2 for p, a in f.events if p == '/api/look'))
    f.paused = True
    time.sleep(2.4)
    paused = views()
    assert 'standbySetup' in paused and 'camPhoto' not in paused
    f.paused = False
    time.sleep(1)
    assert 'camPhoto' in views(), 'camera controls did not resume'
    f.camera = False
    time.sleep(.8)
    print('Stalled drag, camera margins, standby and recovery passed', flush=True)

    f.delay = .38
    for _ in range(4):
        shell('input tap 540 1260')
        time.sleep(.3)
    f.delay = 0
    time.sleep(1.2)
    f.polls.clear()
    time.sleep(2.7)
    ticks = f.polls.copy()
    assert 4 <= len(ticks) <= 6 and min(b-a for a, b in zip(ticks, ticks[1:])) > .4, ticks
    propose('replacement')
    replacement = views()
    assert 'connectBtn' in replacement and replacement['hostInput'].get('text') == address
    shell('input keyevent 4')
    time.sleep(1)
    assert 'handle' in views() and not f.bad_auth, 'old pairing changed after Back'
    print('HTTP poll cadence and preserved pairing passed', flush=True)

    shell('wm size 1650x1800')
    time.sleep(1.2)
    assert screenshot().size == (1650, 1800)
    f.events.clear()
    capture('wide')
    shell('input tap 120 900')
    shell('input tap 825 900')
    wait_for(lambda: len(f.events) >= 2)
    assert [args['down'] for _, args in f.events] == ['1', '0']
    assert all(float(a['x']) == float(a['y']) == .5 for _, a in f.events)
    f.events.clear()
    shell('input motionevent DOWN 825 900')
    wait_for(lambda: len(f.events) > 0)
    shell('input keyevent HOME')
    wait_for(lambda: not f.visible)
    shell('input motionevent UP 825 900')
    assert [path for path, _ in f.events] == ['/api/touch', '/api/touch', '/api/lock'], f.events
    assert f.events[1][1].get('cancel') == '1'
    shell('wm size 1080x2160')
    f.events.clear()
    f.polls.clear()
    f.ready = False
    shell(*launch)
    wait_for(lambda: len(f.polls) >= 3)
    assert not f.events, 'wake sent during loading'
    capture('waiting')
    # The native game can become ready between MJPEG subscriptions.
    before = len(f.polls)
    f.viewer = False
    f.ready = True
    wait_for(lambda: len(f.polls) >= before + 3)
    assert not f.events, 'used wake before video was subscribed'
    f.interrupt_wake = True
    f.viewer = True
    wait_for(lambda: not f.ready)
    after_rejection = len(f.polls)
    wait_for(lambda: len(f.polls) >= after_rejection + 2)
    assert [path for path, _ in f.events] == ['/api/unlock'], 'replayed while loading'
    f.ready = True
    wait_for(lambda: f.visible)
    assert 'handle' in views() and not f.bad_auth
    assert [path for path, _ in f.events] == ['/api/unlock'] * 2, f.events
    print('Loading, rejected wake and one successful retry passed', flush=True)
    assert screenshot().getpixel((540, 30))[2] > 80
    print('Wide layout, drag teardown, stow and exact-fit resume passed', flush=True)

    f.ws = True
    wait_for(lambda: f.upgrades > 0)
    # The first post-upgrade tick may already have been scheduled in HTTP mode.
    f.polls.clear()
    wait_for(lambda: len(f.polls) >= 3)
    ticks = f.polls.copy()
    assert f.upgrades == 1 and not f.bad_auth
    assert all(1.85 < b-a < 2.8 for a, b in zip(ticks, ticks[1:])), ticks
    print('Authenticated WebSocket and single two-second heartbeat passed', flush=True)
    phone_editor(f)

    def push_route(route, camera=False):
        data = json.dumps(dict(t='status', batch_input=True, phone_visible=True,
                               viewer=True, game_hooked=True, ws=True, frame_routes=True,
                               scoped_input=True, route_id=route, camera=camera,
                               menu_touch=not camera, touch=True)).encode()
        f.ws_connection.sendall(b'\x81\x7e' + len(data).to_bytes(2, 'big') + data)

    f.events.clear()
    f.frame_route = 49
    f.camera = True
    f.menu_touch = False
    f.image = HOME[:2] + b'\xff\xef\x00\x10IFRT1:00000031' + HOME[2:]
    push_route(49, camera=True)
    wait_for(lambda: 'camPhoto' in views())
    tap(views()['camZoomOut'])
    shell('input swipe 200 600 640 600 250')
    wait_for(lambda: any(a.get('action') == 'zoom_out' for p, a in f.events)
             and any(a.get('t') == 'look' and abs(float(a['dx'])) > 2 for p, a in f.events))
    assert all(p == '/api/ws' and a.get('route_id') == 49 for p, a in f.events), f.events
    f.camera = False
    print('Scoped WebSocket zoom and camera pan passed', flush=True)

    # Delay a push until its page has already been replaced. The newer
    # video should trigger one status check instead of a heartbeat wait.
    f.menu_touch = f.touch = True
    f.frame_route = 50
    f.image = HOME[:2] + b'\xff\xef\x00\x10IFRT1:00000032' + HOME[2:]
    push_route(50)
    wait_for(lambda: views()['handle'].get('content-desc') == 'Phone controls')
    previous = len(f.polls)
    wait_for(lambda: len(f.polls) > previous)
    previous = len(f.polls)
    f.frame_route = 51
    f.image = LIGHT[:2] + b'\xff\xef\x00\x10IFRT1:00000033' + LIGHT[2:]
    wait_for(lambda: len(f.polls) > previous, timeout=1.4)
    time.sleep(.22)
    assert len(f.polls) == previous + 1, 'repeated a status check for the same image'
    push_route(50)
    assert views()['handle'].get('content-desc') == 'Phone controls', 'late push disabled new page'
    print('Video-first status recovery and stale WebSocket push passed', flush=True)

    # The initial push can arrive after the newer HTTP status and video.
    # Reproduce it on the actual socket, then send a real in-game close.
    hidden = b'{"t":"status","batch_input":true,"phone_visible":false,"ws":true}'
    frame = bytes([0x81, len(hidden)]) + hidden
    f.events.clear()
    previous = len(f.polls)
    f.ws_connection.sendall(frame)
    wait_for(lambda: len(f.polls) > previous)
    assert 'handle' in views(), 'late hidden snapshot ended the new session'
    f.visible = False
    f.ws_connection.sendall(frame)
    wait_for(lambda: views().get('status', {}).get('text') == 'Slide to unlock')
    assert not f.events, 'a status change must not inject wake or stow'
    wait_for(lambda: f.ws_connection in f.ws_closed)
    assert f.upgrades == 1 and 'noticeCard' not in views(), 'legacy standby opened a socket'
    print('Stale WebSocket close ignored and real game close confirmed', flush=True)
    f.image, f.frame_route, f.menu_touch = HOME, None, False
    shell('setprop', 'log.tag.iFruitAudio', 'DEBUG')
    try:
        test_standby_notices(f, launch, SoundProbe(f))
    finally:
        shell("setprop log.tag.iFruitAudio ''")


def check_emulator_ports():
    # Probe the local console and ADB port without listing other devices.
    # The AVD name below is still required in case another process wins the race.
    if PORT % 2 or not 5554 <= PORT <= 5682:
        raise SystemExit('Set IFRUIT_EMULATOR_PORT to an even port from 5554 to 5682.')
    for port in (PORT, PORT + 1):
        try:
            with socket.socket() as probe:
                probe.bind(('127.0.0.1', port))
        except OSError as error:
            raise SystemExit(f'Port {port} unavailable. Set IFRUIT_EMULATOR_PORT to another free even port.') from error


def _avd_scratch():
    # Writable emulator images can consume hundreds of MB on RAM-backed /tmp.
    def memory_backed(path):
        kind = subprocess.check_output(['stat', '-f', '-c', '%T', '--', path],
                                       text=True, stderr=subprocess.DEVNULL)
        return kind.strip() in ('tmpfs', 'ramfs')

    if sys.platform != 'linux' or any(os.getenv(key) for key in ('TMPDIR', 'TEMP', 'TMP')):
        return tempfile.TemporaryDirectory()
    try:
        if memory_backed(tempfile.gettempdir()):
            cache = Path(os.getenv('XDG_CACHE_HOME', ''))
            if not cache.is_absolute():
                cache = Path.home() / '.cache'
            cache.mkdir(mode=0o700, parents=True, exist_ok=True)
            if not memory_backed(cache):
                return tempfile.TemporaryDirectory(prefix='ifruit-avd-', dir=cache)
    except (OSError, subprocess.CalledProcessError, RuntimeError):
        pass  # An unavailable probe or cache should never prevent the test.
    return tempfile.TemporaryDirectory()


@contextmanager
def disposable_avd(profile='pixel_6'):
    """Yield private scratch storage while a verified, temporary AVD is running."""
    check_emulator_ports()
    with _avd_scratch() as avds:
        env = dict(os.environ, ANDROID_HOME=str(SDK), ANDROID_AVD_HOME=avds)
        subprocess.run([SDK / 'cmdline-tools/latest/bin/avdmanager', 'create', 'avd', '-n', NAME,
                        '-k', 'system-images;android-36;default;x86_64', '-d', profile],
                       input=b'no\n', env=env, check=True, stdout=subprocess.DEVNULL)
        with subprocess.Popen([SDK / 'emulator/emulator', '-avd', NAME, '-no-snapshot', '-no-window',
                               '-no-audio', '-no-boot-anim', '-gpu', os.getenv('IFRUIT_EMULATOR_GPU', 'swangle'),
                               '-port', str(PORT)],
                              env=env, stdout=subprocess.DEVNULL) as emulator:
            try:
                adb('wait-for-device', timeout=90)
                if NAME not in adb('emu', 'avd', 'name').decode().splitlines():
                    raise RuntimeError('Unexpected AVD')
                if emulator.poll() is not None:
                    raise RuntimeError('Disposable emulator exited during startup')
                wait_for(lambda: shell('getprop sys.boot_completed') == '1', timeout=90)
                yield Path(avds)
            finally:
                emulator.terminate()
                try:
                    emulator.wait(timeout=12)
                except subprocess.TimeoutExpired:
                    emulator.kill()


@contextmanager
def fixture(handler=Fixture):
    with ThreadingHTTPServer(('127.0.0.1', 0), handler) as f:
        f.events, f.polls, f.image = [], [], HOME
        f.delay = f.delay_press = 0
        f.reject_press = False
        f.touch = f.visible = True
        f.ws = f.paused = f.camera = f.bad_auth = f.view_only = f.menu_touch = f.managed_app = False
        f.ready, f.interrupt_wake = True, False
        f.frame_route = None
        f.landscape = False
        f.standby_notices = False
        f.upgrades = f.streams = 0
        f.ws_connections = []
        f.ws_closed = []
        threading.Thread(target=f.serve_forever, daemon=True).start()
        try:
            yield f
        finally:
            f.shutdown()


def main(exercise=test_app, *, profile='pixel_6', handler=Fixture, check_log=None, apk_path=None):
    with fixture(handler) as f, disposable_avd(profile) as scratch:
        test_relay(f, scratch, exercise, check_log, apk_path=apk_path)


if __name__ == '__main__':
    main()
