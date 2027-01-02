"""Verify integrated standby/live nav pills, real tile+icon rendering, and opt-in teleport."""
import io
import re
import threading
import time
import urllib.parse

from PIL import Image

import emulator as e
from camera_emulator import require_avd
from emulator import capture, push_json, shell, tap, views, wait_for
from handset_emulator import setup_control


def make_tile_png(sparse=False):
    img = Image.new('RGBA', (256, 256))
    if not sparse:
        img.paste((48, 175, 200, 255), (0, 0, 256, 256))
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


def bounds_of(view):
    return tuple(map(int, re.findall(r'-?\d+', view.get('bounds'))))


def verify_split_controls(f, label, expected_width=None, edge_gap=None, notice_id=310):
    ui = {}
    def ready():
        nonlocal ui
        ui = views()
        return all(key in ui for key in ('liveGpsDivider', 'livePhonePane', 'stream',
                                         'gpsMap', 'cockpitExpand')) and ui['gpsMap'].get('enabled') == 'true'
    try:
        wait_for(ready, timeout=15)
    except AssertionError as error:
        capture('gps-split-not-ready-' + label)
        relevant = {key: (ui[key].get('bounds'), ui[key].get('enabled'))
                    for key in ('liveGpsDivider', 'livePhonePane', 'gpsMap', 'cockpitExpand')
                    if key in ui}
        raise AssertionError(f'{label} split did not become ready: {relevant}') from error
    phone = bounds_of(ui['livePhonePane'])
    divider = bounds_of(ui['liveGpsDivider'])
    canvas = bounds_of(ui['gpsCanvas'])
    assert bounds_of(ui['stream']) == phone
    assert phone[2] == divider[0] and divider[2] == canvas[0], (phone, divider, canvas)
    if expected_width is not None:
        assert canvas[2] - phone[0] == expected_width, (phone, canvas)

    def edges():
        result = views()
        cockpit = bounds_of(result['cockpitPane'])
        rail = bounds_of(result['gpsMap'])
        map_bounds = bounds_of(result['gpsCanvas'])
        assert map_bounds[2] > rail[2] and cockpit[2] < rail[0], (cockpit, rail, map_bounds)
        if edge_gap is not None:
            assert map_bounds[2] - rail[2] == edge_gap, (rail, map_bounds, edge_gap)
        return result

    edges()
    x, y = (divider[0] + divider[2]) // 2, (divider[1] + divider[3]) // 2
    divider_width = divider[2] - divider[0]
    delta = -divider_width if phone[2] - phone[0] > 5 * divider_width else divider_width
    shell('input', 'swipe', x, y, x + delta, y, 500)
    wait_for(lambda: bounds_of(views()['livePhonePane'])[2] != phone[2])
    tap(views()['liveGpsDivider'])
    wait_for(lambda: bounds_of(views()['livePhonePane'])[0] > phone[0])
    swapped = edges()
    assert bounds_of(swapped['gpsCanvas'])[0] == phone[0]
    assert bounds_of(swapped['stream']) == bounds_of(swapped['livePhonePane'])
    capture('gps-split-swapped-' + label)

    # Verify liveNotice stays strictly inside livePhonePane when swapped.
    def push_notice(nid):
        f.standby_notices = True
        # CompanionClient.Notice rejects remaining_ms > 10_000.
        f.stow_notice = (time.monotonic() + 9.5,
                         dict(id=nid, kind='notice', name='Marina', body='Meet by the pier'))
        push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True, phone_visible=True))

    def notice_shown():
        push_notice(notice_id)
        res = views()
        return 'liveCard' in res or 'liveCompact' in res
    wait_for(notice_shown)
    notice_ui = views()
    swapped_pane = bounds_of(notice_ui['livePhonePane'])
    if 'liveCard' in notice_ui:
        card = bounds_of(notice_ui['liveCard'])
        assert card[0] >= swapped_pane[0] and card[2] <= swapped_pane[2], (card, swapped_pane)
    if 'liveCompact' in notice_ui:
        compact_notice = bounds_of(notice_ui['liveCompact'])
        assert compact_notice[0] >= swapped_pane[0] and compact_notice[2] <= swapped_pane[2], (compact_notice, swapped_pane)

    tap(swapped['liveGpsDivider'])
    wait_for(lambda: bounds_of(views()['livePhonePane'])[0] == phone[0])

    # Open phone controls from handle in split mode and confirm controls and liveCard
    # render and accept touches above gpsSheet and liveGpsDivider.
    tap(views()['handle'])
    wait_for(lambda: 'closeControls' in views() and 'sheet' in views())
    ctrl_ui = views()
    ctrl_divider = bounds_of(ctrl_ui['liveGpsDivider'])
    sheet_bounds = bounds_of(ctrl_ui['sheet'])
    if label == 'expanded' or sheet_bounds[1] >= 160:
        # Use a fresh notice ID after controls opens because NoticeState never extends
        # an existing ID's deadline and UIAutomator dumps can consume the 10s TTL.
        def expanded_notice_shown():
            push_notice(notice_id + 10)
            return 'liveCard' in views()
        try:
            wait_for(expanded_notice_shown)
        except AssertionError as error:
            capture('gps-split-expanded-controls')
            snap = views()
            raise AssertionError(
                f'{label} liveCard missing above sheet {sheet_bounds}; visible={sorted(snap)}') from error
        ctrl_ui = views()
        assert bounds_of(ctrl_ui['liveCard'])[3] <= bounds_of(ctrl_ui['sheet'])[1], (
            bounds_of(ctrl_ui['liveCard']), bounds_of(ctrl_ui['sheet']))
    assert bounds_of(ctrl_ui['closeControls'])[0] >= ctrl_divider[2], (
        bounds_of(ctrl_ui['closeControls']), ctrl_divider)
    tap(ctrl_ui['closeControls'])
    wait_for(lambda: 'closeControls' not in views())
    tap(views()['handle'])
    wait_for(lambda: 'closeControls' in views())
    shell('input keyevent 4')
    wait_for(lambda: 'closeControls' not in views()
             and 'liveGpsDivider' in views() and 'gpsCanvas' in views())
    f.stow_notice = None
    f.standby_notices = False
    push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True, phone_visible=True))
    wait_for(lambda: 'liveCard' not in views() and 'liveCompact' not in views())

    ui = edges()
    scale = ui['gpsScale'].get('text')
    tap(ui['gpsOut'])
    wait_for(lambda: views()['gpsScale'].get('text') != scale)
    tap(views()['gpsMap'])
    wait_for(lambda: 'gpsFullMap' in views())
    tap(views()['gpsFullMap'])
    wait_for(lambda: 'gpsRecenter' in views())
    rec_ui = views()
    ro = bounds_of(rec_ui['gpsReadout'])
    rc = bounds_of(rec_ui['gpsRecenter'])
    assert (ro[2] <= rc[0] or rc[2] <= ro[0] or ro[3] <= rc[1] or rc[3] <= ro[1]), (ro, rc)

    compact = {}
    def shows_compact_telemetry():
        nonlocal compact
        push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True))
        compact = views()
        item = compact.get('cockpitExpand')
        summary = item.get('content-desc', '') if item is not None else ''
        return '54 km/h' in summary and 'Full map' in summary
    wait_for(shows_compact_telemetry)
    cockpit = bounds_of(compact['cockpitPane'])
    guidance = bounds_of(compact['gpsGuidance'])
    assert cockpit[3] - cockpit[1] <= guidance[3] - guidance[1]
    assert cockpit[0] >= guidance[2] or cockpit[1] >= guidance[3]
    assert 'cockpitUnits' not in compact
    capture('gps-split-compact-' + label)
    tap(compact['cockpitExpand'])
    wait_for(lambda: 'cockpitCollapse' in views())
    expanded = views()
    assert 'cockpitExpand' not in expanded and 'cockpitUnits' in expanded
    assert bounds_of(expanded['cockpitPane'])[3] > cockpit[3]
    capture('gps-split-expanded-' + label)
    tap(expanded['cockpitCollapse'])
    wait_for(lambda: 'cockpitExpand' in views())
    assert bounds_of(views()['cockpitPane'])[3] == cockpit[3]
    tap(views()['gpsRecenter'])
    wait_for(lambda: 'gpsRecenter' not in views())

    # Close and reopen split GPS at the same dimensions to confirm cockpit re-sync.
    tap(views()['gpsDone'])
    wait_for(lambda: 'gpsCanvas' not in views() and 'liveGpsDivider' not in views()
             and 'liveNavPill' in views())
    tap(views()['liveNavPill'])
    wait_for(lambda: 'liveGpsDivider' in views() and 'gpsCanvas' in views()
             and 'cockpitExpand' in views())
    edges()
    print(f'{label}: split resize and swap, liveNotice/controls, zoom and layers, cockpit expand/collapse and reopen passed', flush=True)


def verify_wide_controls(f):
    portrait = views()
    edge_gap = bounds_of(portrait['gpsCanvas'])[2] - bounds_of(portrait['gpsMap'])[2]
    assert 'liveGpsDivider' not in portrait and edge_gap > 0

    for idx, (width, height, label) in enumerate(((2400, 1040, 'landscape'), (2160, 2350, 'expanded'))):
        shell('wm size', f'{width}x{height}')
        wait_for(lambda: bounds_of(views()['livePhonePane'])[0] == 0
                 and bounds_of(views()['gpsCanvas'])[2] == width, timeout=15)
        verify_split_controls(f, label, width, edge_gap, notice_id=310 + idx)
        # Return to the unlocked phone so the next wide layout must open GPS
        # on its own, just like an unfold while the phone is already visible.
        shell('wm size 1080x2520')
        wait_for(lambda: 'liveNavPill' in views() and 'gpsCanvas' not in views(), timeout=15)


def exercise(f, port, code, local, apk):
    require_avd()
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm size 1080x2520')
    shell('wm dismiss-keyguard')

    tile_png = make_tile_png()
    sparse_png = make_tile_png(sparse=True)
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
            query = urllib.parse.parse_qs(url.query)
            tx, ty = int(query['x'][0]), int(query['y'][0])
            tile_hits.append((int(query['z'][0]), tx, ty))
            if tx < 0 and ty >= 0:
                self.send_error(404)
                return
            payload = sparse_png if tx < 0 else tile_png
            self.send_response(200)
            self.send_header('Content-Type', 'image/png')
            self.send_header('Content-Length', str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)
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

    e.pair_standby(f, local, apk, grant_notifications=True)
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
    map_setup = [True]
    tile_rev = [10]
    route = [None]
    teleports = []
    def inputs():
        return [command for path, command in f.events
                if path == '/api/touch' or path == '/api/ws' and command.get('t') == 'touch']

    def drive():
        index = len(f.events)
        while not end.wait(0.05):
            for path, command in f.events[index:]:
                index += 1
                if path == '/api/ws' and isinstance(command, dict):
                    if command.get('t') == 'gps' and command.get('action') == 'teleport':
                        teleports.append(command)
                    elif command.get('t') == 'gps' and command.get('action') == 'map':
                        revision[0] += 1
                        push_json(f, {
                            't': 'gps',
                            'ttl_ms': 1500,
                            'revision': revision[0],
                            # Icon changes must not refill the entire map.
                            'map_rev': revision[0],
                            'tile_rev': tile_rev[0],
                            'map_bounds': [-14336, -11264, 7168, 13312],
                            'map_setup': map_setup[0],
                            'has_tiles': True,
                            'world': [128.0, 128.0],
                            'origin': 'int-test',
                            'offset': [0, 0],
                            'heading': 0,
                            'route': [],
                            'pin': route[0],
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
        # 1. Expand standby nav pill -> verify real tile fetched and local original icon rendered.
        tap(views()['standbyNavPill'])
        wait_for(lambda: 'gpsCanvas' in views() and len(tile_hits) > 0, timeout=12)
        time.sleep(0.5)
        assert icon_hits == [], f'Expected no /api/gps/icon requests, got {icon_hits}'
        ui = views()
        assert 'gpsFollow' not in ui and 'gpsClear' not in ui
        assert ui['gpsHeading'].get('text') == 'Navigation'
        bounds = bounds_of(ui['gpsCanvas'])
        # NW has no data, SW has only roads. Both should share the same neutral
        # underlay. Wait for a SW road so a wholly blank map can't pass.
        left, top, right, bottom = bounds
        west = (right - left) // 10
        south = round(.60 * (bottom - top))

        def western_road():
            row = e.screenshot().crop((left, top + south, left + (right - left) // 3, top + south + 1))
            return sum(n for n, rgb in row.getcolors(row.width) if min(rgb) > 205) > 16

        wait_for(western_road, timeout=10)
        img = e.screenshot().crop(bounds)
        for y in [round(.35 * img.height), south]:
            pixel = img.getpixel((west, y))
            assert max(abs(a - b) for a, b in zip(pixel, (135, 154, 157))) < 16, pixel
        missing = [q for q in tile_hits if q[1] < 0 <= q[2]]
        assert missing and len(set(missing)) == len(missing), f'Expected one request per empty tile: {missing}'
        # Check that the synthetic land tint (195,210,155) or ocean tint (48,175,200) is painted.
        small = img.resize((64, 64))
        pixels = small.get_flattened_data() if hasattr(small, 'get_flattened_data') else small.getdata()
        painted = sum(1 for r, g, b in pixels if (g > 150 and r > 150) or (b > 170 and g > 140))
        assert painted > 500, f'Expected rendered map tiles on gpsCanvas, got {painted} matching pixels'
        # The Food marker is 120 m east of centre on the 1,200 m north-up map.
        # Target the visible marker for the gestures below, not the player.
        x = img.width // 2 + round(min(img.size) * 120 / 1200)
        y = img.height // 2
        marker = img.crop((x - 45, y - 45, x + 45, y + 45))
        colors = marker.getcolors(marker.width * marker.height)
        assert sum(n for n, (r, g, b) in colors if r > 235 and 130 < g < 180 and b < 65) > 80
        # Stay inside the plate outline. The centre can fall in the gap between the buns.
        glyph = img.crop((x - 12, y - 12, x + 12, y + 12))
        dark = sum(n for n, rgb in glyph.getcolors(glyph.width * glyph.height) if max(rgb) < 60)
        assert dark >= 35, f'Missing dark glyph inside the orange Food marker: {dark} pixels'
        cx, cy = bounds[0] + x, bounds[1] + y
        capture('gps-tiles')
        print(f'Map tiles ({len(tile_hits)}) rendered and POIs use local original icons', flush=True)

        # 2. Teleport toggle defaults OFF -> long press sends NO teleport command.
        shell('input', 'swipe', cx, cy, cx, cy, 700)
        ui = views()
        assert 'gpsCanvas' in ui and 'gpsConfirm' not in ui and not teleports
        assert not any(c.get('t') == 'gps' and c.get('action') != 'map'
                       for path, c in f.events if path == '/api/ws')
        print('Long-press teleport blocked while default OFF', flush=True)

        # Explore the nominal 21×24 game grid without issuing any game action.
        tap(ui['gpsMap'])
        wait_for(lambda: 'gpsFullMap' in views())
        layers = views()
        hint = 'Zoom out and pan across the in-game map once'
        assert layers['gpsFullMapHint'].get('text') == hint
        capture('gps-layers')
        tap(layers['gpsFullMap'])
        wait_for(lambda: 'gpsRecenter' in views() and '22.9 km' in views()['gpsScale'].get('text'))
        assert views()['gpsInstruction'].get('text') == hint
        # Every z4 tile intersecting the supplied world should be requested
        # once, including the 404 quadrant. Parent requests are separate.
        expected = {(4, x, y) for x in range(-4, 2) for y in range(-3, 4)}
        try:
            wait_for(lambda: expected.issubset(tile_hits), timeout=18)
        except AssertionError:
            capture('gps-coverage-timeout')
            print('Unrequested world tiles:', sorted(expected.difference(tile_hits)),
                  'Received:', tile_hits, flush=True)
            raise
        assert all(tile_hits.count(q) == 1 for q in expected)
        assert any(q[0] == 5 for q in tile_hits)
        capture('gps-full-map')
        map_setup[0] = False
        wait_for(lambda: views()['gpsInstruction'].get('text') != hint)
        tile_rev[0] += 1
        wait_for(lambda: tile_hits.count((4, -1, 0)) == 2, timeout=10)
        tap(views()['gpsRecenter'])
        wait_for(lambda: '1.2 km' in views()['gpsScale'].get('text'))
        ui = views()
        for _ in range(4):
            tap(ui['gpsOut'])
            time.sleep(.25)
        wait_for(lambda: 'gpsRecenter' in views() and '22.9 km' in views()['gpsScale'].get('text'))
        tap(views()['gpsIn'])
        wait_for(lambda: '9.6 km' in views()['gpsScale'].get('text'))
        route[0] = [120, 0]
        wait_for(lambda: 'gpsFollow' in views())
        tap(views()['gpsMap'])
        wait_for(lambda: 'gpsFullMap' in views())
        tap(views()['gpsFullMap'])
        wait_for(lambda: 'gpsFollow' in views() and views()['gpsFollow'].get('content-desc') == 'Follow route')
        tap(views()['gpsFollow'])
        wait_for(lambda: '540 m' in views()['gpsScale'].get('text'))
        route[0] = None
        wait_for(lambda: 'gpsFollow' not in views())
        assert not any(c.get('t') == 'gps' and c.get('action') != 'map'
                       for path, c in f.events if path == '/api/ws')
        print('Full map, icon and tile revisions, recenter and route return passed', flush=True)

        tap(views()['gpsPlaces'])
        def food_row_visible():
            rows = views()
            return ('placeIcon' in rows and rows.get('placeName') is not None
                    and rows['placeName'].get('text') == 'Food')
        wait_for(food_row_visible)
        row = e.screenshot().crop(bounds_of(views()['placeIcon']))
        orange = sum(n for n, (r, g, b) in row.getcolors(row.width * row.height)
                     if r > 220 and 115 < g < 190 and b < 105)
        assert orange >= 60 and not icon_hits, (orange, icon_hits)
        capture('gps-food-search-row')
        tap(views()['gpsCollapsePlaces'])
        wait_for(lambda: 'gpsCollapsePlaces' not in views())

        tap(views()['gpsDone'])
        wait_for(lambda: 'standbySetup' in views())

        # 3. Enable chkGpsTeleport in Setup (scroll inside Setup ScrollView), confirm checked="false" initially.
        tap(views()['standbySetup'])
        wait_for(lambda: 'setup' in views())
        option = setup_control('chkGpsTeleport', max_swipes=12)
        assert option.get('checked') == 'false', 'Expected chkGpsTeleport default false'
        tap(option)
        assert views()['chkGpsTeleport'].get('checked') == 'true'
        connect = setup_control('connectBtn', up=True, max_swipes=12)
        before = f.upgrades
        f.viewer = True
        tap(connect)
        wait_for(lambda: f.upgrades > before and 'handle' in views(), timeout=20)
        # Saving Setup starts a viewing session. Close it from the fixture
        # before exercising GPS and the next explicit wake from standby.
        f.visible = f.viewer = False
        e.push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True))
        def locked_with_navigation():
            locked = views()
            return ('standbyNavPill' in locked and locked.get('status') is not None
                    and locked['status'].get('text') == 'Slide to unlock')
        wait_for(locked_with_navigation, timeout=15)

        # 4. Open GPS, long-press POI -> confirmation popup -> Teleport sends exact WS frame.
        prior = revision[0]
        tap(views()['standbyNavPill'])
        wait_for(lambda: revision[0] > prior and 'gpsWorld' in views())
        shell('input', 'swipe', cx, cy, cx, cy, 750)
        assert not teleports, 'Teleport sent before confirmation'
        e.dialog_item('Teleport')
        wait_for(lambda: len(teleports) == 1, timeout=6)
        selected = teleports[0]['revision']
        assert prior < selected <= revision[0]
        assert teleports == [dict(t='gps', action='teleport', revision=selected, x=120, y=0)], teleports
        print('Opt-in long-press teleport confirmation popup sent exact WS frame', flush=True)
        tap(views()['gpsDone'])
        wait_for(locked_with_navigation)

        # 5. Live iFruit top Dynamic-Island nav pill + auto-hide in Camera Pro + zero stray phone touches.
        assert not f.visible
        standby = views()
        _, standby_top, _, _ = bounds_of(standby['standbyBrand'])
        capture('gps-standby-pill')
        left, top, right, bottom = bounds_of(standby['standbyUnlock'])
        margin = (right - left) // 10
        unlocks = sum(path == '/api/unlock' for path, _ in f.events)
        shell('input', 'swipe', left + margin, (top + bottom) // 2,
              right - margin, (top + bottom) // 2, 350)
        f.viewer = True
        wait_for(lambda: f.visible and 'handle' in views(), timeout=15)
        assert sum(path == '/api/unlock' for path, _ in f.events) == unlocks + 1
        assert not inputs(), f'Unlock gesture leaked touch to phone: {inputs()}'
        push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True, phone_visible=True))
        wait_for(lambda: 'liveNavPill' in views() and 'liveNavText' in views(), timeout=15)
        live = views()
        left, top, right, bottom = bounds_of(live['liveNavPill'])
        _, _, label_right, _ = bounds_of(live['liveNavText'])
        assert abs((left + right) / 2 - 540) <= 2, (left, right)
        assert abs(top - standby_top) <= 2, (top, standby_top)
        assert right - label_right >= 0.42 * (bottom - top), (right, label_right, top, bottom)
        capture('gps-live-pill')
        tap(live['liveNavPill'])
        wait_for(lambda: 'gpsCanvas' in views(), timeout=8)
        time.sleep(0.3)
        assert not inputs(), f'Opening liveNavPill leaked touch to phone: {inputs()}'
        f.drive = dict(vehicle=True, vehicle_mps=15, distance=516, bearing=30)
        verify_wide_controls(f)
        f.drive = None
        wait_for(lambda: 'liveNavPill' in views(), timeout=8)
        # The live phone polls HTTP as well as receiving status pushes.
        # Keep both channels on the same route throughout the UI transition.
        f.camera = True
        push_json(f, dict(e.Fixture.status(f), t='status'))
        wait_for(lambda: 'cameraBar' in (ui := views()) and 'liveNavPill' not in ui, timeout=8)
        assert not f.bad_auth and not inputs() and len(teleports) == 1 and not icon_hits
        print('Live top nav pill appeared, expanded with zero stray touches, and hid in Camera Pro', flush=True)
    finally:
        end.set()
        worker.join(timeout=3)
        e.Fixture.do_GET = orig_do_get
        e.Fixture.status = staticmethod(orig_status)
        try:
            shell('wm size reset')
        except Exception:
            pass


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Run with Python assertions enabled')
    apk = e.ROOT / 'android/iFruitCompanion.apk'
    if not apk.is_file():
        raise SystemExit('Build the APK with android/build.sh first')
    e.main(exercise, apk_path=apk)
