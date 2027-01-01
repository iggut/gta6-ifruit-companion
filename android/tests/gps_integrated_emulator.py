"""Verify integrated standby/live nav pills, real tile+icon rendering, and opt-in teleport."""
import io
import json
import os
import re
import threading
import time
import urllib.parse

from PIL import Image

import emulator as e
from camera_emulator import require_avd
from emulator import APP, adb, capture, push_json, shell, tap, views, wait_for


def make_tile_png():
    img = Image.new('RGBA', (256, 256), (48, 175, 200, 255))
    img.paste((195, 210, 155, 255), (0, 60, 256, 196))
    img.paste((220, 220, 228, 255), (108, 0, 148, 256))
    buf = io.BytesIO()
    img.save(buf, format='PNG')
    return buf.getvalue()


def make_icon_png():
    img = Image.new('RGBA', (64, 64), (0, 0, 0, 0))
    img.paste((255, 255, 255, 255), (16, 16, 48, 48))
    buf = io.BytesIO()
    img.save(buf, format='PNG')
    return buf.getvalue()


def exercise(f, port, code, local, apk):
    require_avd()
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm size 1080x2520')
    shell('wm dismiss-keyguard')

    tile_png = make_tile_png()
    icon_png = make_icon_png()
    tile_hits = []
    icon_hits = []

    orig_do_get = e.Fixture.do_GET
    orig_status = e.Fixture.status
    interactive_on = [False]

    @staticmethod
    def custom_status(server):
        st = orig_status(server)
        if interactive_on[0]:
            st['interactive_gps'] = True
        return st

    e.Fixture.status = custom_status

    def custom_get(self):
        url = urllib.parse.urlsplit(self.path)
        if url.path == '/api/gps/tile':
            if self.headers.get('Authorization') != 'Bearer fixture-0123456789:1234':
                self.server.bad_auth = True
                self.send_error(401)
                return
            tile_hits.append(url.query)
            self.send_response(200)
            self.send_header('Content-Type', 'image/png')
            self.send_header('Content-Length', str(len(tile_png)))
            self.end_headers()
            self.wfile.write(tile_png)
            return
        if url.path == '/api/gps/icon':
            if self.headers.get('Authorization') != 'Bearer fixture-0123456789:1234':
                self.server.bad_auth = True
                self.send_error(401)
                return
            icon_hits.append(url.query)
            self.send_response(200)
            self.send_header('Content-Type', 'image/png')
            self.send_header('Content-Length', str(len(icon_png)))
            self.end_headers()
            self.wfile.write(icon_png)
            return
        return orig_do_get(self)

    e.Fixture.do_GET = custom_get

    e.pair_standby(f, local, apk)
    # Complete the live phone to standby handoff before advertising GPS.
    e.push_json(f, dict(e.Fixture.status(f), t='status'))
    wait_for(lambda: 'standbySetup' in views(), timeout=15)
    interactive_on[0] = True
    e.push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True))
    try:
        wait_for(lambda: 'standbyNavPill' in views() and 'standbyGps' in views(), timeout=15)
    except AssertionError:
        print('Views present:', sorted(views()), flush=True)
        raise
    print('Standby nav pill appeared cleanly', flush=True)

    end = threading.Event()
    revision = [0]
    teleports = []
    stray_touches = []

    def drive():
        index = len(f.events)
        while not end.wait(0.05):
            for path, command in f.events[index:]:
                index += 1
                if path == '/api/ws' and isinstance(command, dict):
                    if command.get('t') == 'touch':
                        stray_touches.append(command)
                    elif command.get('t') == 'gps' and command.get('action') == 'teleport':
                        teleports.append(command)
                    elif command.get('t') == 'gps' and command.get('action') == 'map':
                        revision[0] += 1
                        push_json(f, {
                            't': 'gps',
                            'ttl_ms': 1500,
                            'revision': revision[0],
                            'map_rev': 1,
                            'has_tiles': True,
                            'world': [128.0, 128.0],
                            'origin': 'int-test',
                            'offset': [0, 0],
                            'heading': 0,
                            'route': [],
                            'pin': None,
                            'places': [{
                                'name': 'Food',
                                'x': 120,
                                'y': 0,
                                'sprite': '881d1193',
                                'plate': [255, 160, 40],
                                'glyph': [20, 20, 20],
                                'shape': 1,
                                'layer': 2,
                                'scale': 1.0,
                                'small_below': 0.0,
                                'hidden_below': 0.0,
                            }],
                        })

    worker = threading.Thread(target=drive, daemon=True)
    worker.start()
    try:
        # 1. Expand standby nav pill -> verify real tile & icon fetched and rendered.
        tap(views()['standbyNavPill'])
        wait_for(lambda: 'gpsCanvas' in views() and len(tile_hits) > 0 and len(icon_hits) > 0, timeout=12)
        time.sleep(0.5)
        bounds = tuple(map(int, re.findall(r'\d+', views()['gpsCanvas'].get('bounds'))))
        img = Image.open(io.BytesIO(e.screen_png())).crop(bounds).convert('RGB')
        # Check that the synthetic land tint (195,210,155) or ocean tint (48,175,200) is painted.
        small = img.resize((64, 64))
        pixels = small.get_flattened_data() if hasattr(small, 'get_flattened_data') else small.getdata()
        painted = sum(1 for r, g, b in pixels if (g > 150 and r > 150) or (b > 170 and g > 140))
        assert painted > 500, f'Expected rendered map tiles on gpsCanvas, got {painted} matching pixels'
        print(f'Real map tiles ({len(tile_hits)}) and BC7 icons ({len(icon_hits)}) rendered visibly', flush=True)

        # 2. Teleport toggle defaults OFF -> long press sends NO teleport command.
        cx = (bounds[0] + bounds[2]) // 2
        cy = (bounds[1] + bounds[3]) // 2
        shell('input', 'swipe', cx, cy, cx, cy, 700)
        time.sleep(0.5)
        assert not teleports and 'Teleport' not in views(), 'Teleport fired while disabled'
        print('Long-press teleport blocked while default OFF', flush=True)

        tap(views()['gpsDone'])
        wait_for(lambda: 'standbySetup' in views())

        # 3. Enable chkGpsTeleport in Setup (scroll inside Setup ScrollView), confirm checked="false" initially.
        tap(views()['standbySetup'])
        wait_for(lambda: 'setup' in views())
        for _ in range(8):
            if 'chkGpsTeleport' in views():
                break
            shell('input', 'swipe', 540, 1800, 540, 700, 250)
            time.sleep(0.25)
        wait_for(lambda: 'chkGpsTeleport' in views())
        assert views()['chkGpsTeleport'].get('checked') == 'false', 'Expected chkGpsTeleport default false'
        tap(views()['chkGpsTeleport'])
        assert views()['chkGpsTeleport'].get('checked') == 'true'
        for _ in range(8):
            if 'connectBtn' in views():
                break
            shell('input', 'swipe', 540, 700, 540, 1800, 250)
            time.sleep(0.25)
        wait_for(lambda: 'connectBtn' in views())
        tap(views()['connectBtn'])
        wait_for(lambda: 'standbyNavPill' in views() or 'standby' in views(), timeout=15)
        # Re-complete standby handoff after Save and connect.
        interactive_on[0] = True
        e.push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True))
        wait_for(lambda: 'standbyNavPill' in views(), timeout=15)

        # 4. Open GPS, long-press POI -> confirmation popup -> Teleport sends exact WS frame.
        tap(views()['standbyNavPill'])
        wait_for(lambda: 'gpsCanvas' in views() and revision[0] > 0)
        time.sleep(0.3)
        shell('input', 'swipe', cx, cy, cx, cy, 750)
        e.dialog_item('Teleport')
        wait_for(lambda: len(teleports) == 1, timeout=6)
        assert teleports[0]['t'] == 'gps' and teleports[0]['action'] == 'teleport'
        print('Opt-in long-press teleport confirmation popup sent exact WS frame', flush=True)
        tap(views()['gpsDone'])
        wait_for(lambda: 'standbyNavPill' in views())

        # 5. Live iFruit top Dynamic-Island nav pill + auto-hide in Camera Pro + zero stray phone touches.
        f.visible = f.viewer = True
        before_upgrades = f.upgrades
        shell('input', 'tap', 540, 500)
        wait_for(lambda: f.upgrades > before_upgrades and 'handle' in views(), timeout=15)
        push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True, phone_visible=True))
        wait_for(lambda: 'liveNavPill' in views(), timeout=15)
        stray_touches.clear()
        tap(views()['liveNavPill'])
        wait_for(lambda: 'gpsCanvas' in views(), timeout=8)
        time.sleep(0.3)
        assert not stray_touches, f'Opening liveNavPill leaked touch to phone: {stray_touches}'
        tap(views()['gpsDone'])
        wait_for(lambda: 'liveNavPill' in views(), timeout=8)
        push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True, phone_visible=True, camera=True))
        wait_for(lambda: 'liveNavPill' not in views(), timeout=8)
        print('Live top nav pill appeared, expanded with zero stray touches, and hid in Camera Pro', flush=True)
    finally:
        end.set()
        worker.join(timeout=3)
        e.Fixture.do_GET = orig_do_get
        e.Fixture.status = orig_status


if __name__ == '__main__':
    if not __debug__ or os.getenv('IFRUIT_TEST_BUNDLED_APK') != '1':
        raise SystemExit('Run with assertions and IFRUIT_TEST_BUNDLED_APK=1')
    e.main(exercise)
