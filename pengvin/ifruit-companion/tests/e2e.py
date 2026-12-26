#!/usr/bin/env python3
"""Fully automated end-to-end check of the iFruit Companion PengVIn mod.

Launches the title when it is not running, presses Enter/A on the title screen until the game
loads into the world, then drives the phone through the mod's HTTP API and checks status and
streamed frames:

  1. title loads into the game (game_hooked true) after the Enter/A press (a virtual keyboard
     on /dev/uinput drives the title screen's PLAYER prompt; wtype is not used because its
     Return key arrives as Esc/Back), then the character steps out of the vehicle the save
     starts in (Triangle = E key) so the Camera app is not "Unavailable" 
  2. /api/status fields (version, touch, third_person_phone, hidden phone)
  3. /stream delivers a 512x1024 JPEG frame
  4. UP opens the phone (phone_visible, mode phone, frames keep coming)
  5. Camera app: tap the Camera icon -> mode camera (viewfinder frame), selfie, exit
  6. Gallery app: card shows a photo (not the grey placeholder)
  7. Left-edge back swipe (adb, when a device is attached) sends exactly one Back
  8. phone stows with /api/lock

Exit code 0 when every executed check passed. Frames are saved for evidence.

Usage: python3 tests/e2e.py [--keep-open] [--no-launch] [--no-device] [--frames DIR]
"""

import argparse
import http.client
import json
import os
import re
import shutil
import signal
import struct
import subprocess
import sys
import threading
import time
import urllib.request
import xml.etree.ElementTree as ET

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..'))
DEFAULT_CFG = os.path.expanduser('~/.local/share/PengVIn/mods/.pengvin/data/ifruit-companion/companion.json')
PENGVIN = os.path.expanduser('~/.local/share/PengVIn/current/pengvin')
def relay_urls():
    override = os.environ.get('IFRUIT_RELAY_URL')
    if override:
        return [override.rstrip('/')]
    urls = ['http://127.0.0.1:8768']
    if shutil.which('tailscale'):
        try:
            addr = subprocess.check_output(['tailscale', 'ip', '-4'], stderr=subprocess.DEVNULL,
                                           text=True, timeout=3).strip()
            if re.fullmatch(r'(?:[0-9]{1,3}\.){3}[0-9]{1,3}', addr):
                urls.append(f'http://{addr}:8768')
        except (OSError, subprocess.SubprocessError):
            pass
    return urls


BASE_CANDIDATES = relay_urls()

# Camera button positions on the 512x1024 phone screen (normalized).
CAMERA_ICON = (93 / 512, 493 / 1024)
GALLERY_ICON = (410 / 512, 493 / 1024)
SNAPMATIC_ICON = (95 / 512, 605 / 1024)
# The heart of the first Snapmatic post, in the widget tree's screen space (its bounds are
# (19..50, 819..854) from the card's top left); the drawn heart sits a little higher in the
# 512x1024 frame (rows 758..800, x 15..70).
HEART_TAP = (34.5 / 512, 836 / 1024)
HEART_BOX = (15, 758, 70, 800)
PLACEHOLDER_GREY = (193, 196, 201)


class CheckFailed(Exception):
    pass


class Report:
    def __init__(self):
        self.rows = []

    def record(self, name, ok, detail='', skipped=False):
        state = 'SKIP' if skipped else ('PASS' if ok else 'FAIL')
        self.rows.append((state, name, detail))
        print(f'[{state}] {name}' + (f' — {detail}' if detail else ''), flush=True)

    def check(self, name, ok, detail=''):
        self.record(name, ok, detail)
        if not ok:
            raise CheckFailed(name)

    def summary(self):
        passed = sum(1 for s, _, _ in self.rows if s == 'PASS')
        failed = sum(1 for s, _, _ in self.rows if s == 'FAIL')
        skipped = sum(1 for s, _, _ in self.rows if s == 'SKIP')
        print(f'\n{passed} passed, {failed} failed, {skipped} skipped', flush=True)
        return failed == 0


def desktop_env():
    """Make sure the Wayland/Hyprland variables are present (running from a cron/ssh shell)."""
    uid = os.getuid()
    env = os.environ.copy()
    env.setdefault('XDG_RUNTIME_DIR', f'/run/user/{uid}')
    if 'WAYLAND_DISPLAY' not in env:
        sock = os.path.join(env['XDG_RUNTIME_DIR'], 'wayland-1')
        env['WAYLAND_DISPLAY'] = 'wayland-1' if os.path.exists(sock) else 'wayland-0'
    if 'DISPLAY' not in env:
        env['DISPLAY'] = ':0'
    if 'HYPRLAND_INSTANCE_SIGNATURE' not in env:
        hypr = os.path.join(env['XDG_RUNTIME_DIR'], 'hypr')
        try:
            # A crashed instance leaves its directory (and hyprland.lock) behind; only the live
            # one has a .socket.sock — take the newest of those.
            names = [n for n in os.listdir(hypr)
                     if os.path.exists(os.path.join(hypr, n, '.socket.sock'))]
            names.sort(key=lambda n: os.path.getmtime(os.path.join(hypr, n, '.socket.sock')))
            if names:
                env['HYPRLAND_INSTANCE_SIGNATURE'] = names[-1]
        except OSError:
            pass
    return env


ENV = desktop_env()


def load_creds():
    path = os.environ.get('IFRUIT_COMPANION_JSON', DEFAULT_CFG)
    with open(path) as fh:
        data = json.load(fh)
    return data['token'], data['pin']


class Api:
    def __init__(self):
        self.token, self.pin = load_creds()
        self.base = None

    def _query(self, path, params):
        q = f't={self.token}&pin={self.pin}'
        for key, value in params.items():
            q += f'&{key}={value}'
        return f'{path}?{q}'

    def pick_base(self, timeout=2.0):
        for base in BASE_CANDIDATES:
            host, port = base.split('//', 1)[1].split(':')
            try:
                conn = http.client.HTTPConnection(host, int(port), timeout=timeout)
                conn.request('GET', self._query('/api/status', {}))
                resp = conn.getresponse()
                resp.read()
                if resp.status == 200:
                    self.base = base
                    return base
            except OSError:
                continue
        return None

    def _hostport(self):
        host, port = self.base.split('//', 1)[1].split(':')
        return host, int(port)

    def status(self, timeout=5.0):
        # The relay answers 503 for a moment while its upstream link is (re)connecting.
        for attempt in range(4):
            conn = http.client.HTTPConnection(*self._hostport(), timeout=timeout)
            try:
                conn.request('GET', self._query('/api/status', {}))
                resp = conn.getresponse()
                body = resp.read()
                if resp.status == 200:
                    return json.loads(body)
                if resp.status != 503 or attempt == 3:
                    raise CheckFailed(f'/api/status returned {resp.status}')
            except OSError:
                if attempt == 3:
                    raise
            finally:
                conn.close()
            time.sleep(0.4)
        raise CheckFailed('/api/status unavailable')

    def post(self, path, timeout=10.0, **params):
        conn = http.client.HTTPConnection(*self._hostport(), timeout=timeout)
        try:
            conn.request('POST', self._query(path, params), body=b'')
            resp = conn.getresponse()
            body = resp.read()
            if resp.status != 200:
                raise CheckFailed(f'{path} returned {resp.status}: {body[:120]!r}')
            return json.loads(body)
        finally:
            conn.close()

    def btn(self, name, ms=55):
        return self.post('/api/input', btn=name, ms=ms)

    def touch(self, nx, ny, down):
        return self.post('/api/touch', x=f'{nx:.4f}', y=f'{ny:.4f}', down=down)

    def tap(self, nx, ny, hold=0.09):
        self.touch(nx, ny, 1)
        time.sleep(hold)
        self.touch(nx, ny, 0)


class Stream:
    """Holds /stream open and remembers the latest complete JPEG frame."""

    def __init__(self, token, pin, host, port):
        self.query = f'?t={token}&pin={pin}'
        self.host, self.port = host, port
        self.lock = threading.Lock()
        self.jpeg = None
        self.seq = 0
        self.connected = False
        self.stopped = False
        self.thread = threading.Thread(target=self._run, daemon=True)
        self.thread.start()

    def _run(self):
        while not self.stopped:
            conn = None
            try:
                conn = http.client.HTTPConnection(self.host, self.port, timeout=15)
                conn.request('GET', '/stream' + self.query)
                resp = conn.getresponse()
                if resp.status == 200:
                    self.connected = True
                buf = b''
                while not self.stopped:
                    chunk = resp.read1(65536)
                    if not chunk:
                        break
                    buf += chunk
                    while True:
                        start = buf.find(b'\xff\xd8')
                        end = buf.find(b'\xff\xd9', start + 2) if start >= 0 else -1
                        if start < 0 or end < 0:
                            break
                        jpeg = buf[start:end + 2]
                        buf = buf[end + 2:]
                        with self.lock:
                            self.jpeg = jpeg
                            self.seq += 1
            except OSError:
                pass
            finally:
                if conn is not None:
                    try:
                        conn.close()
                    except OSError:
                        pass
            if not self.stopped:
                time.sleep(0.5)

    def wait_frame(self, after_seq, timeout=4.0):
        deadline = time.time() + timeout
        while time.time() < deadline:
            with self.lock:
                if self.seq > after_seq and self.jpeg is not None:
                    return self.jpeg
            time.sleep(0.05)
        return None

    def stop(self):
        self.stopped = True


def jpeg_dims(data):
    i = 2
    while i + 9 < len(data):
        if data[i] != 0xFF:
            i += 1
            continue
        marker = data[i + 1]
        if marker in (0xD8, 0xD9) or 0xD0 <= marker <= 0xD7:
            i += 2
            continue
        length = struct.unpack('>H', data[i + 2:i + 4])[0]
        if marker in (0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF):
            height, width = struct.unpack('>HH', data[i + 5:i + 9])
            return width, height
        i += 2 + length
    return None


def title_running():
    try:
        out = subprocess.run(['hyprctl', 'clients', '-j'], env=ENV, capture_output=True, text=True, timeout=5).stdout
        return any(c.get('class') == 'pengvin-title' for c in json.loads(out))
    except Exception:
        return False


def uinput_key(code=28, hold=0.08):
    """Press and release one evdev key through a virtual keyboard on /dev/uinput.

    Real evdev key codes reach the title's keyboard path: KEY_ENTER (28) is what the title
    screen's PLAYER prompt wants. (wtype's Return arrives as VK 0x1b = Esc instead — it reads
    as Back, so wtype must not be used for the title screen.)
    """
    import fcntl
    UI_SET_EVBIT, UI_SET_KEYBIT, UI_DEV_CREATE, UI_DEV_DESTROY = 0x40045564, 0x40045565, 0x5501, 0x5502
    fd = os.open('/dev/uinput', os.O_WRONLY | os.O_NONBLOCK)
    try:
        fcntl.ioctl(fd, UI_SET_EVBIT, 1)          # EV_KEY
        for key in {28, 30, 17, 18, code}:        # KEY_ENTER, KEY_A, KEY_W, KEY_E
            fcntl.ioctl(fd, UI_SET_KEYBIT, key)
        name = b'iFruit Companion E2E'
        dev = name.ljust(80, b'\0') + struct.pack('<4HI', 3, 0x1234, 0x5678, 1, 0) + b'\0' * (64 * 4 * 4)
        os.write(fd, dev)
        fcntl.ioctl(fd, UI_DEV_CREATE)
        time.sleep(0.4)
        active = subprocess.check_output(['hyprctl', 'activewindow', '-j'], env=ENV, timeout=5)
        if json.loads(active or '{}').get('class') != 'pengvin-title':
            raise CheckFailed('title lost keyboard focus')
        os.write(fd, struct.pack('qqHHi', 0, 0, 1, code, 1))
        os.write(fd, struct.pack('qqHHi', 0, 0, 0, 0, 0))       # SYN_REPORT
        time.sleep(hold)
        os.write(fd, struct.pack('qqHHi', 0, 0, 1, code, 0))
        os.write(fd, struct.pack('qqHHi', 0, 0, 0, 0, 0))
        time.sleep(0.12)
    finally:
        try:
            fcntl.ioctl(fd, UI_DEV_DESTROY)
        except OSError:
            pass
        os.close(fd)


def focus_title():
    """Give the title window keyboard focus (the mod only injects keys while it is focused)."""
    if title_running():
        result = subprocess.run(['hyprctl', 'dispatch', 'focuswindow', 'class:pengvin-title'],
                                env=ENV, capture_output=True)
        if result.returncode:
            subprocess.run(['hyprctl', 'dispatch', 'hl.dsp.focus({window="class:pengvin-title"})'],
                           env=ENV, capture_output=True)


def title_log_tail(nbytes=400000):
    """The running title's log (PengVIn keeps ~/.local/state/PengVIn/runs/last.log current)."""
    path = os.path.expanduser('~/.local/state/PengVIn/runs/last.log')
    try:
        with open(path, 'rb') as fh:
            fh.seek(0, 2)
            size = fh.tell()
            fh.seek(max(0, size - nbytes))
            return fh.read().decode('utf-8', 'replace')
    except OSError:
        return ''


def world_state():
    """'vehicle' while Rico's input context says the character sits in a vehicle, 'foot' when on
    foot in the loaded world, None while the title is still loading.

    Reads the log backwards in chunks: other mods can spam the tail fast enough that the last
    input-context line is megabytes back."""
    path = os.path.expanduser('~/.local/state/PengVIn/runs/last.log')
    try:
        with open(path, 'rb') as fh:
            fh.seek(0, 2)
            pos = fh.tell()
            carry = b''
            for _ in range(64):                 # at most 16 MB back
                start = max(0, pos - 262144)
                fh.seek(start)
                chunk = fh.read(pos - start) + carry
                lines = chunk.split(b'\n')
                carry = lines[0] if start > 0 else b''
                for raw in reversed(lines[1:] if start > 0 else lines):
                    line = raw.decode('utf-8', 'replace')
                    if 'input context changed' not in line:
                        continue
                    if 'vehicle veh=true' in line:
                        return 'vehicle'
                    if 'vehicle veh=false' in line or 'walking=true' in line:
                        return 'foot'
                pos = start
                if pos <= 0:
                    break
    except OSError:
        pass
    return None


def press_enter(attempt=0):
    """Press Enter (then A on later attempts) at the title screen so the title loads into the game."""
    code = 28 if attempt % 3 != 2 else 30
    try:
        uinput_key(code)
    except Exception as exc:
        print(f'press_enter failed: {exc}', flush=True)


def launch_title():
    log_dir = os.environ.get('XDG_RUNTIME_DIR', '/tmp')
    log_path = os.path.join(log_dir if os.access(log_dir, os.W_OK) else '/tmp', 'ifruit-e2e-title.log')
    log = open(log_path, 'ab')
    proc = subprocess.Popen(['setsid', PENGVIN, 'run'], env=ENV, stdin=subprocess.DEVNULL,
                            stdout=log, stderr=subprocess.STDOUT)
    print(f'launched title (pid {proc.pid}, log {log_path})', flush=True)
    return proc


def wait_for(api, fn, timeout, interval=0.1):
    deadline = time.time() + timeout
    while time.time() < deadline:
        value = fn()
        if value:
            return value
        time.sleep(interval)
    return None


def wait_hooked(api, timeout=300):
    """Wait for the mod to hook the player, pressing Enter/A at the title screen as needed."""
    started = time.time()
    presses = 0
    last_press = 0.0
    while time.time() - started < timeout:
        if api.base is None and api.pick_base(timeout=1.0) is None:
            api.base = None
        if api.base is not None:
            try:
                st = api.status()
                if st.get('game_hooked'):
                    return st, presses, time.time() - started
            except (OSError, CheckFailed):
                pass
            # The title screen's PLAYER prompt waits for Enter/A to load into the game.
            if time.time() - started > 5 and time.time() - last_press > 4 and title_running():
                focus_title()
                press_enter(presses)
                presses += 1
                last_press = time.time()
                # Re-discover the base URL if the mod's server just came up.
                api.base = None
        time.sleep(1.0)
    return None, presses, time.time() - started


def adb_device():
    try:
        out = subprocess.run(['adb', 'devices'], capture_output=True, text=True, timeout=8).stdout
        return any(line.split('\t')[1].strip() == 'device' for line in out.splitlines()[1:] if '\t' in line)
    except Exception:
        return False


def view_bounds(xml, name):
    try:
        nodes = ET.fromstring(xml).iter('node')
    except ET.ParseError:
        return None
    for node in nodes:
        if node.get('resource-id') == 'com.gta6.ifruit:id/' + name:
            bounds = tuple(map(int, re.findall(r'-?\d+', node.get('bounds', ''))))
            if len(bounds) == 4 and bounds[2] > bounds[0] and bounds[3] > bounds[1]:
                return bounds
    return None


def live_bounds(xml):
    if 'resource-id="com.gta6.ifruit:id/handle"' in xml:
        return view_bounds(xml, 'stream')
    return None


def swipe_path(bounds):
    left, top, right, bottom = bounds
    width = min(right - left, (bottom - top) / 2)
    x, y = (left + right) // 2, (top + bottom) // 2
    return round(x - width * .475), y, x, y


def adb_shell(*args):
    return subprocess.run(['adb', 'shell', *map(str, args)], capture_output=True,
                          text=True, timeout=20, check=True).stdout


def app_focused():
    windows = adb_shell('dumpsys', 'window')
    return bool(re.search(r'mCurrentFocus=Window\{[^}\n]* com\.gta6\.ifruit/', windows))


def reopen(api):
    # Stow reports hidden at the start of the animation. The game ignores
    # the first Up during that transition. Unlock is conditional on hidden.
    for _ in range(3):
        api.post('/api/unlock')
        if wait_for(api, lambda: api.status().get('mode') == 'phone', 1.6):
            return True
    return False


def check_swipe(api):
    focus_title()
    api.post('/api/lock')
    if not wait_for(api, lambda: api.status().get('phone_visible') is False, 7):
        return False, 'could not stow before swipe check'
    adb_shell('input', 'keyevent', '224')
    adb_shell('wm', 'dismiss-keyguard')
    adb_shell('am', 'start', '-W', '--display', '0', '-n', 'com.gta6.ifruit/.MainActivity')
    if not wait_for(api, app_focused, 5, .4):
        return False, 'companion has no focused window on the device'
    time.sleep(.8)
    if not reopen(api):
        return False, 'could not open phone'
    woke = False
    for _ in range(3):
        time.sleep(.6)
        xml = adb_shell('uiautomator dump /data/local/tmp/ifruit-check.xml >/dev/null && '
                        'cat /data/local/tmp/ifruit-check.xml && rm /data/local/tmp/ifruit-check.xml')
        bounds = live_bounds(xml)
        if bounds:
            break
        standby = view_bounds(xml, 'standby')
        if standby and not woke and app_focused():
            _, _, x, y = swipe_path(standby)
            adb_shell('input', '-d', 0, 'tap', x, y)
            woke = True
    if not bounds:
        return False, 'the active display does not show the live stream'
    before = api.status()
    if before.get('mode') != 'phone' or not app_focused():
        return False, 'lost focus or phone view before swipe'
    path = swipe_path(bounds)
    adb_shell('input', '-d', 0, 'swipe', *path, 200)
    hidden = wait_for(api, lambda: api.status().get('phone_visible') is False, 4)
    after = api.status()
    count = after['back_presses'] - before['back_presses'] if 'back_presses' in before else None
    return bool(hidden and count in (None, 1)), f'swipe {path}, Back presses {count}, mode {after.get("mode")}'


def frame_pixels(jpeg):
    try:
        from io import BytesIO
        from PIL import Image
    except ImportError:
        return None
    try:
        img = Image.open(BytesIO(jpeg)).convert('RGB')
        return img
    except Exception:
        return None


def page_content(img, kind):
    """Check a page-specific toolbar and the content below its clipping region."""
    gray = img.convert('L')
    title = sum(gray.crop((155, 0, 365, 75)).histogram()[:130])
    body = sum(gray.crop((20, 100, 490, 490)).histogram()[:130])
    if kind == 'comments':
        arrow = sum(gray.crop((0, 0, 100, 75)).histogram()[:130])
        header = 90 < arrow < 220 and 950 < title < 1300
    else:
        # The Back chevron and BuckMe logo occupy only part of a white toolbar.
        # A single pixel can land on the background or a JPEG artefact.
        area = img.crop((0, 0, 100, 75)).convert('RGB')
        colours = (area.getpixel((x, y)) for y in range(area.height) for x in range(area.width))
        if kind == 'buckme':
            matches = sum(b > g+40 and b > r+20 for r,g,b in colours)
        else:
            matches = sum(r > b+50 and r > g+50 for r,g,b in colours)
        header = title < 100 and matches >= 80
    return header and body > (40000 if kind == 'buckme' else 2000), body


def gallery_photo(panel):
    # The opening animation contains a near-white frame. A single pixel
    # different from the grey placeholder cannot establish a photo is visible.
    beside = panel.getpixel((256, 620))
    low, high = panel.crop((64, 164, 444, 445)).convert('L').getextrema()
    return all(abs(c - 250) <= 15 for c in beside) and high - low > 20


def check_phone_view(api, report):
    # PengVIn can switch after the first home frame, as the character
    # finishes taking out the handset. Check the actual camera state.
    for _ in range(10):
        view = api.status()
        if (view.get('first_person') is not False or not view.get('phone_visible')
                or not view.get('viewer') or view.get('camera')):
            report.check('third-person-pickup', False, 'lost the third-person phone view during pickup')
        time.sleep(0.1)
    report.check('third-person-pickup', True, 'third person held with the viewer connected')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--keep-open', action='store_true', help='leave the phone open at the end')
    parser.add_argument('--no-launch', action='store_true', help='do not start the title if it is not running')
    parser.add_argument('--no-device', action='store_true', help='skip the adb back-swipe check')
    parser.add_argument('--pages', action='store_true', help='verify depth-clipped pages on patched PengVIn')
    parser.add_argument('--phone-view', action='store_true',
                        help='check that a connected viewer keeps a third-person pickup on foot')
    parser.add_argument('--frames', default=os.path.join(os.environ.get('TMPDIR', '/tmp'), 'ifruit-e2e-frames'),
                        help='directory for evidence frames')
    args = parser.parse_args()
    os.makedirs(args.frames, exist_ok=True)
    report = Report()

    def save(name, jpeg):
        path = os.path.join(args.frames, name)
        with open(path, 'wb') as fh:
            fh.write(jpeg)
        return path

    api = Api()
    stream = None
    try:
        # 1. Title -> in game.
        launched = not title_running()
        if launched:
            if args.no_launch:
                report.check('title-running', False, 'no pengvin-title window (and --no-launch)')
            launch_title()
            time.sleep(3)
        st, presses, elapsed = wait_hooked(api)
        report.check('title-loaded', st is not None,
                     f'game_hooked after {elapsed:.1f}s, {presses} Enter/A press(es)'
                     if st is not None else 'game_hooked never became true')
        report.check('status-api',
                     st.get('touch') is True and st.get('third_person_phone') is True
                     and st.get('mode') == 'hidden' and st.get('camera') is False,
                     f"version {st.get('version')}, touch {st.get('touch')}, "
                     f"third_person_phone {st.get('third_person_phone')}, mode {st.get('mode')}")
        print(f"mod version {st.get('version')}", flush=True)

        # 2. Stream — connected first: the phone only opens in 3rd person while a viewer is
        # attached (has_viewer()).
        host, port = api._hostport()
        stream = Stream(api.token, api.pin, host, port)
        if not wait_for(stream, lambda: stream.connected, 5.0):
            report.check('stream-connect', False, '/stream did not connect')
        time.sleep(0.25)

        def wait_frame(min_wait=1.0, timeout=4.0):
            seq = stream.seq
            time.sleep(min_wait)
            return stream.wait_frame(seq, timeout=timeout)

        def is_drawn(jpeg):
            """The title draws the phone screen black for a frame or two when it opens."""
            if jpeg is None:
                return False
            img = frame_pixels(jpeg)
            if img is None:
                return len(jpeg) > 25000
            data = img.convert('L').resize((64, 128)).tobytes()
            return sum(data) / len(data) > 12

        def wait_drawn(timeout=6.0):
            """Wait for a phone frame that is not the black/transition frame."""
            deadline = time.time() + timeout
            while time.time() < deadline:
                with stream.lock:
                    jpeg = stream.jpeg
                if is_drawn(jpeg):
                    return jpeg
                seq = stream.seq
                stream.wait_frame(seq, 0.4)
            return None

        # The loaded save seats the character in a vehicle a few seconds after the world appears
        # (Rico's input context turns to "vehicle veh=true") and the phone's Camera app is
        # "Unavailable" in a vehicle. Step out of it with Triangle — PAD_TRIANGLE = E in the RICO
        # binds, pressed as KEY_E on a uinput keyboard (a real key press works where the mod's
        # injected /api/input key does not).
        state = None
        settle = time.time() + 40.0
        while time.time() < settle:
            state = world_state()
            if state == 'vehicle' or (state == 'foot' and not launched):
                break
            time.sleep(0.5)
        if state == 'vehicle':
            time.sleep(1.5)
            for _ in range(4):
                uinput_key(18)  # KEY_E
                time.sleep(2.5)
                if world_state() == 'foot':
                    break
            state = world_state()
        report.check('leave-vehicle', state == 'foot',
                     'character on foot' if state == 'foot' else f'world state {state!r}')

        # A real movement key ("left stick" in the RICO binds) wakes the title's input handling:
        # right after the load the title ignores injected keys (/api/input, touch) until it has
        # seen a real input event, so without this the phone button below does nothing.
        focus_title()
        uinput_key(17, 0.35)                      # KEY_W — forward (left stick)
        time.sleep(0.4)

        # 3. Open the phone with UP (a viewer is connected, so 3rd-person suppression is on).
        if args.phone_view:
            before = api.status()
            report.check('third-person-start', before.get('first_person') is False
                         and before.get('viewer') and not before.get('phone_visible'),
                         'start in third person with a connected viewer and stowed phone')
        # game_hooked comes true while the save is still loading (the player ped exists first);
        # the phone button is ignored until the world is interactive, so press UP again until the
        # phone answers.
        opened = False
        deadline = time.time() + 60.0
        while time.time() < deadline:
            focus_title()
            api.btn('UP')
            opened = wait_for(api, lambda: api.status().get('phone_visible'), 2.5, interval=0.05) is True
            if opened:
                break
            time.sleep(0.5)
        report.check('phone-open', opened, 'phone_visible after UP')
        frame = wait_drawn()
        report.check('phone-frame', frame is not None and jpeg_dims(frame) == (512, 1024),
                     f'frame dims {jpeg_dims(frame) if frame else None}, {len(frame) if frame else 0} bytes')
        save('01_phone_open.jpg', frame)
        time.sleep(0.5)
        if args.phone_view:
            check_phone_view(api, report)

        # 4. Camera app: tap the Camera icon, retrying from the home screen if needed.
        camera_mode = False
        kept = False
        for _ in range(4):
            if not api.status().get('phone_visible'):
                api.btn('UP')
                wait_for(api, lambda: api.status().get('phone_visible'), 4.0)
                wait_drawn(4.0)
                time.sleep(0.5)
            api.tap(*CAMERA_ICON)
            camera_mode = wait_for(api, lambda: api.status().get('camera'), 2.5) is True
            if camera_mode:
                kept = True
                break
            # Not at home: one Back returns to the phone home screen (or stows from home).
            api.btn('B')
            time.sleep(1.2)
        report.check('camera-mode', camera_mode, 'camera flag true via Camera icon tap')
        frame = wait_frame(0.4)
        report.check('camera-frame', frame is not None and jpeg_dims(frame) == (512, 1024),
                     f'viewfinder frame dims {jpeg_dims(frame) if frame else None}')
        save('02_camera.jpg', frame)
        api.post('/api/camera', action='take')
        time.sleep(1.0)
        api.post('/api/camera', action='selfie')
        time.sleep(1.2)
        report.check('camera-selfie', api.status().get('camera') is True,
                     'camera flag stays true after selfie')
        save('03_camera_selfie.jpg', wait_frame(0.3) or b'')
        # The exit key can land while the camera app is still opening and be lost, so retry.
        exited = False
        for _ in range(4):
            api.post('/api/camera', action='exit')
            exited = wait_for(
                api, lambda: not api.status().get('phone_visible') and not api.status().get('camera'), 1.5) is True
            if exited:
                break
        report.check('camera-exit', exited,
                     'phone stowed and camera false after exit')

        if not st.get('first_person'):
            time.sleep(.7)
            report.check('camera-third-person', api.status().get('first_person') is False,
                         'third person restored after camera exit')

        # 5. Gallery app: reopen the phone and tap the Gallery icon (retrying from home if needed).
        # After leaving the Camera app the phone may reopen into the camera viewfinder again;
        # leave it again so the next open lands on the home screen.
        try:
            import PIL
        except ImportError:
            report.check('gallery-photo', False, 'Pillow is required for image checks')
        gallery_ok = False
        gallery_frame = None
        for _ in range(6):
            st = api.status()
            if st.get('camera'):
                api.post('/api/camera', action='exit')
                wait_for(api, lambda: not api.status().get('camera'), 3.0)
                time.sleep(0.6)
                st = api.status()
            if not st.get('phone_visible'):
                api.btn('UP')
                wait_for(api, lambda: api.status().get('phone_visible'), 4.0)
                if api.status().get('camera'):
                    continue
                wait_drawn(4.0)
                time.sleep(0.5)
            api.tap(*GALLERY_ICON)
            time.sleep(1)
            deadline = time.monotonic() + 4
            while time.monotonic() < deadline:
                gallery_frame = stream.wait_frame(stream.seq, 1.5)
                img = frame_pixels(gallery_frame) if gallery_frame else None
                if img is not None and gallery_photo(img):
                    gallery_ok = True
                    break
            if gallery_ok:
                break
            # Not the Gallery screen: one Back, then try again (B from home just stows; the next
            # attempt reopens the phone).
            api.btn('B')
            time.sleep(1.2)
        report.check('gallery-photo', gallery_ok, 'photo detail inside card' if gallery_ok else 'missing photo or Pillow')
        save('04_gallery.jpg', gallery_frame or b'')

        # 5b. Snapmatic: tap the heart of the first post. The game has no focused widget for the
        # heart itself — the touch layer opens the Post options (F), Accepts Like and goes Back.
        # The heart fills in, so the dark pixels in its box more than double.
        heart_ok = False
        heart_detail = ''
        heart_frame = None
        for _ in range(3):
            api.btn('B')                       # back to the phone home screen
            time.sleep(1.1)
            api.tap(*SNAPMATIC_ICON)
            time.sleep(2.6)
            f0 = wait_drawn(2.5) or wait_frame(0.3)
            img0 = frame_pixels(f0) if f0 else None
            if img0 is None:
                heart_detail = 'no frame'
                continue
            l0 = img0.convert('L')

            def dark_count(img):
                x0, y0, x1, y1 = HEART_BOX
                return sum(1 for y in range(y0, y1) for x in range(x0, x1) if img.getpixel((x, y)) < 120)

            before_dark = dark_count(l0)
            api.tap(*HEART_TAP)
            time.sleep(2.6)
            f1 = wait_drawn(2.5) or wait_frame(0.3)
            heart_frame = f1
            img1 = frame_pixels(f1) if f1 else None
            if img1 is None:
                heart_detail = 'no frame after tap'
                continue
            after_dark = dark_count(img1.convert('L'))
            heart_detail = f'heart dark px {before_dark} -> {after_dark}'
            if after_dark - before_dark > 150 and after_dark * 2 > before_dark * 3:
                heart_ok = True
                break
        report.check('snapmatic-like', heart_ok, heart_detail)
        save('05_snapmatic_like.jpg', heart_frame or b'')

        if args.pages:
            def page(name, kind):
                # A toolbar alone is not a page. Check the header shape and
                # contrast inside the body across multiple fresh frames.
                checks = []
                # BuckMe animates its card in after the header appears.
                # Wait for the body, then require three complete frames in a row.
                time.sleep(1)
                deadline = time.monotonic() + 7
                while time.monotonic() < deadline and len(checks) < 3:
                    jpeg = stream.wait_frame(stream.seq, 2)
                    img = frame_pixels(jpeg) if jpeg else None
                    if not img:
                        report.check(name, False, 'fresh frame and Pillow required')
                    complete, body = page_content(img, kind)
                    if not checks and not complete:
                        continue
                    checks.append((complete, body))
                save(name + '.jpg', jpeg)
                report.check(name, len(checks) == 3 and all(ok for ok, _ in checks),
                             f'header and body dark pixels {checks}')

            api.tap(218 / 512, 321 / 1024)
            page('06_snapmatic_comments', 'comments')
            api.btn('B')
            time.sleep(1)
            api.btn('B')
            time.sleep(1)
            api.tap(204 / 512, 493 / 1024)
            page('07_buckme', 'buckme')
            api.btn('B')
            time.sleep(1)
            api.tap(204 / 512, 606 / 1024)
            time.sleep(1.2)
            api.tap(200 / 512, 344 / 1024)
            page('08_news_story', 'story')

        # 6. Back to home, then the left-edge swipe (Fold7 app) should send one Back and stow.
        if not args.no_device and adb_device():
            try:
                passed, detail = check_swipe(api)
            except subprocess.SubprocessError as exc:
                passed, detail = False, f'ADB failed ({type(exc).__name__})'
            report.check('back-swipe', passed, detail)
            report.check('phone-reopen', reopen(api),
                         'phone reopened after swipe')
            time.sleep(1.0)
        else:
            reason = 'disabled by --no-device' if args.no_device else 'no adb device attached'
            report.record('back-swipe', True, reason, skipped=True)

        # 7. Stow.
        if not args.keep_open:
            api.post('/api/lock')
            report.check('phone-stow', wait_for(api, lambda: not api.status().get('phone_visible'), 6.0) is True,
                         'phone hidden after /api/lock')
        ok = report.summary()
        return 0 if ok else 1
    except CheckFailed as exc:
        print(f'failed check: {exc}', flush=True)
        report.summary()
        return 1
    finally:
        if stream is not None:
            stream.stop()


if __name__ == '__main__':
    sys.exit(main())
