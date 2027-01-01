"""Capture standby, GPS and live transitions on the signed APK in a disposable AVD.

Set IFRUIT_SCREENSHOTS to a directory for the optional PNGs. Only the loopback
relay, the synthetic route below and the existing phone fixture supply content.
"""
import os
import re
import threading
import time
from concurrent.futures import ThreadPoolExecutor

import emulator as e
from camera_emulator import picture, require_avd
from emulator import capture, shell, tap, views, wait_for

# Northbound, right at the first main junction, then left toward the pin.
ROUTE = [[0, 0], [0, 62], [-5, 97], [-5, 113], [0, 146], [0, 176],
         [2, 184], [8, 190], [16, 192], [82, 192], [133, 187],
         [184, 192], [240, 192], [248, 194], [254, 200], [256, 208],
         [256, 286], [261, 337], [256, 384], [256, 448]]
PLACES = [dict(name='Marina Cafe', x=112, y=64, plate=[245, 176, 97]),
          dict(name='North Pier', x=-152, y=192, plate=[91, 215, 239]),
          dict(name='Harbor Market', x=256, y=-126, plate=[113, 220, 160]),
          dict(name='Palm Beach', x=-284, y=-190, plate=[247, 159, 186])]
# Same 4 m bitmap cells as gps_map_emulator.py. Each 128 m block has
# a north-south road on its edges and an east-west road across the middle.
STREETS = '3000000c' * 14 + 'ffffffff' * 4 + '3000000c' * 14


def screen(*required, absent=(), text=None):
    ui = {}

    def ready():
        nonlocal ui
        ui = views()
        return (all(key in ui for key in required) and not any(key in ui for key in absent)
                and all(key in ui and ui[key].get('text') == value for key, value in (text or {}).items()))

    try:
        wait_for(ready, timeout=15)
    except AssertionError:
        print('Expected', required, 'excluding', absent, 'text', text, 'found', sorted(ui), flush=True)
        raise
    return ui


def bounds(node):
    return tuple(map(int, re.findall(r'\d+', node.get('bounds'))))


def swipe(node, start, finish, snapshot=None):
    left, top, right, bottom = bounds(node)
    y = (top + bottom) // 2
    command = ('input', 'swipe', left + round(start * (right - left)), y,
               left + round(finish * (right - left)), y)
    if snapshot and os.getenv('IFRUIT_SCREENSHOTS'):
        with ThreadPoolExecutor(max_workers=1) as pool:
            motion = pool.submit(shell, *command, 1100)
            time.sleep(.55)
            capture(snapshot)
            motion.result()
    else:
        shell(*command, 320)


def search_places(ui):
    tap(ui['gpsGrab'])
    nearby = screen('gpsSearch', 'gpsResults', 'gpsCollapsePlaces')
    capture('gps-nearby')
    tap(nearby['gpsSearch'])
    shell('input', 'text', 'marina')
    matches = screen('gpsSearch', 'gpsResults', 'placeName')
    assert matches['gpsSearch'].get('text') == 'marina'
    assert matches['placeName'].get('text') == 'Marina Cafe'
    capture('gps-search')
    tap(matches['gpsCollapsePlaces'])
    return screen('gpsCanvas', 'gpsPlaces', absent=('gpsSearch',))


def drop_pin(canvas):
    # Default north-up map on the fresh AVD spans 1,200 m on the shorter axis.
    left, top, right, bottom = bounds(canvas)
    scale = min(right - left, bottom - top) / 1200
    east, north = ROUTE[-1]
    shell('input', 'tap', round((left + right) / 2 + east * scale),
          round((top + bottom) / 2 - north * scale))
    card = screen('gpsConfirm', 'gpsCancel')
    assert card['gpsConfirm'].get('text') == 'Set pin'
    return card


def guidance(action='Route overview'):
    ui = screen('gpsHeading', 'gpsCanvas', 'gpsFollow', 'gpsClear', 'gpsSheet', 'gpsDone',
                absent=('gpsRecenter', 'gpsConfirm', 'liveNavPill'))
    assert ui['gpsFollow'].get('content-desc') == action, ui['gpsFollow'].attrib
    assert ui['gpsFollow'].get('enabled') == 'true'
    assert ui['gpsClear'].get('enabled') == 'true'
    heading = ui['gpsHeading'].get('text')
    assert 'Turn right' in heading and '192 m' in heading, heading
    if action == 'Route overview':
        assert ui['gpsSpeed'].get('text') == '58 km/h'
        assert 'gpsWorld' not in ui
    else:
        assert 'gpsWorld' in ui and 'gpsSpeed' not in ui
    return ui


def map_fix(revision, trip):
    # A single fixed destination survives leaving the vehicle. Movement stays
    # within the first northbound segment, so only the relative offsets change.
    north, read_only = trip if trip is not None else (0, False)
    route = [[0, 0]] + [[x, y - north] for x, y in ROUTE[1:]] if trip is not None else []
    reply = dict(t='gps', revision=revision, ttl_ms=1500, origin='standby-test',
                 world=[128, 128 + north], offset=[0, north], heading=0, route=route,
                 pin=route[-1] if route else None, road_step=4,
                 places=[dict(p, y=p['y'] - north) for p in PLACES])
    if read_only:
        reply['read_only'] = True
    return reply


def walking(y):
    ui = screen('gpsCanvas', 'gpsFollow', 'gpsVoice', 'gpsHeading',
                absent=('gpsClear', 'gpsConfirm', 'gpsSpeed', 'gpsRecenter'),
                text={'gpsWorld': f'X 128   Y {y} m'})
    assert ui['gpsFollow'].get('content-desc') == 'Route overview'
    assert ui['gpsHeading'].get('text') == 'Waypoint active'
    assert ui['gpsVoice'].get('enabled') == 'true'
    return ui


def exercise(f, port, code, local, apk):
    require_avd()
    shell('settings put secure immersive_mode_confirmations confirmed')
    # Prevent Android's system Back gesture from masking a broken GPS swipe.
    shell('cmd overlay enable-exclusive --category com.android.internal.systemui.navbar.threebutton')
    wait_for(lambda: shell('settings get secure navigation_mode') == '0')
    shell('wm size 1080x2520')
    shell('wm dismiss-keyguard')
    e.pair_standby(f, local, apk)
    e.push_json(f, dict(e.Fixture.status(f), t='status'))
    idle = screen('standbySetup', 'standbyUnlock', 'status', 'standbyGps', absent=('standbyNavPill',))
    capture('standby')
    assert idle['status'].get('text') == 'Slide to unlock', idle['status'].get('text')
    streams = f.streams
    start = len(f.events)
    stop = threading.Event()
    served = {}
    streets = set()
    trip = None

    def send():
        revision = 0
        index = start
        status_due = 0
        while not stop.wait(.05):
            # A fresh video session can replace the standby WebSocket.
            connection = f.ws_connection
            if connection in f.ws_closed:
                continue
            try:
                if time.monotonic() >= status_due:
                    status = dict(e.Fixture.status(f), t='status', interactive_gps=True)
                    e.push_json(f, status, connection)
                    status_due = time.monotonic() + .25
                for path, command in f.events[index:]:
                    index += 1
                    if path != '/api/ws' or command.get('t') != 'gps' or command.get('action') != 'map':
                        continue
                    revision += 1
                    reply = map_fix(revision, trip)
                    tile = command.get('roads')
                    if tile is not None:
                        reply['roads'] = [*tile, STREETS]
                        streets.add(tuple(tile))
                    served[revision] = (connection, time.monotonic())
                    e.push_json(f, reply, connection)
            except OSError:
                continue  # The relay closed this socket during a handoff.

    def changes():
        return [cmd for path, cmd in f.events[start:] if path == '/api/ws'
                and cmd.get('t') == 'gps' and cmd.get('action') != 'map']

    def confirm(card, action, **coordinates):
        before = len(changes())
        tap(card['gpsConfirm'])
        wait_for(lambda: len(changes()) > before, timeout=5)
        command, = changes()[before:]
        revision = command['revision']
        connection, sent = served[revision]
        assert connection is f.ws_connection and time.monotonic() - sent < 6
        assert command == dict(t='gps', action=action, revision=revision, **coordinates), command

    def unlock_count():
        return sum(path == '/api/unlock' for path, command in f.events[start:])

    f.drive = None
    worker = threading.Thread(target=send, daemon=True)
    worker.start()
    try:
        ui = screen('standbyNavPill', 'standbyGps', absent=('driveInfo', 'standbyMiniMap'))
        capture('standby-navigation')
        tap(ui['standbyGps'])
        gps = screen('gpsCanvas', 'gpsWorld', 'gpsHeading', 'gpsGrab',
                     absent=('gpsClear', 'gpsFollow', 'liveNavPill'))
        assert gps['gpsHeading'].get('text') == 'Navigation'
        wait_for(lambda: len(streets) >= 6)
        capture('gps-empty')
        gps = search_places(gps)
        card = drop_pin(gps['gpsCanvas'])
        capture('gps-confirm')
        tap(card['gpsCancel'])
        gps = screen('gpsCanvas', 'gpsDone', absent=('gpsConfirm', 'gpsClear'))
        assert not changes(), changes()
        print('Nearby search, synthetic streets and cancelling a map pin passed', flush=True)

        # Only publish a route after the relay delivers the user's confirmed tap.
        card = drop_pin(gps['gpsCanvas'])
        assert not changes(), changes()
        confirm(card, 'set', x=ROUTE[-1][0], y=ROUTE[-1][1])
        f.drive = dict(vehicle=True, distance=516, bearing=30, vehicle_mps=16,
                       road_m=704, turn='right', turn_m=192, then='left', then_m=256,
                       remaining_ms=3000)
        trip = (0, False)
        gps = guidance()
        capture('gps-route')
        tap(gps['gpsFollow'])
        overview = guidance('Follow route')
        capture('gps-overview')
        tap(overview['gpsFollow'])
        gps = guidance()
        # A drag within the map should pan, even in the dismissal direction.
        swipe(gps['gpsCanvas'], .32, .72)
        pan = screen('gpsCanvas', 'gpsRecenter', absent=('gpsFollow',))
        capture('gps-panned')
        tap(pan['gpsRecenter'])
        gps = guidance()
        tap(gps['gpsDone'])
        print('Confirmed map tap, automatic follow, overview, pan, recenter and Done passed', flush=True)

        ui = screen('driveInfo', 'standbyMiniMap', 'standbyNavPill', 'standbySetup', absent=('gpsCanvas',))
        assert 'Turn right' in ui['driveInfo'].get('content-desc', '')
        assert ui['standbyMiniMap'].get('clickable') == 'true'
        capture('standby-route')
        tap(ui['standbyNavPill'])
        gps = guidance()
        swipe(gps['gpsSheet'], .012, .80, snapshot='gps-dismiss')
        ui = screen('driveInfo', 'standbyUnlock', absent=('gpsCanvas',))
        capture('standby-after-gps')
        print('Standby route survived reopening GPS and left-edge dismissal', flush=True)

        # Let the fixture answer a real unlock. Setting phone_visible here
        # would let automatic game following hide a broken slider.
        f.viewer = True
        swipe(ui['standbyUnlock'], .09, .29)
        ui = screen('standbyUnlock', absent=('handle',))
        assert f.streams == streams and not f.visible and unlock_count() == 0
        swipe(ui['standbyUnlock'], .09, .93, snapshot='standby-slide')
        wait_for(lambda: f.visible and f.streams > streams, timeout=15)
        live = screen('liveNavPill', 'handle', absent=('standbySetup',))
        assert unlock_count() == 1
        capture('live-route')
        tap(live['liveNavPill'])
        tap(guidance()['gpsDone'])
        screen('liveNavPill', 'handle', absent=('gpsCanvas',))
        print('Short slide stayed closed, full slide woke once, live GPS returned to video', flush=True)

        f.image = picture(None, 0)
        f.camera = True
        screen('cameraBar', absent=('liveNavPill', 'gpsCanvas'))
        capture('camera')
        f.camera = False
        f.image = e.HOME
        screen('liveNavPill', absent=('cameraBar',))
        f.visible = f.viewer = False
        ui = screen('driveInfo', 'standbyUnlock', 'standbyNavPill', absent=('handle', 'liveNavPill'))
        capture('standby-return')
        tap(screen('standbyMiniMap')['standbyMiniMap'])
        guidance()

        # Exit, walk to a second vehicle and enter it without closing the sheet.
        # Phone controls can be blocked while positions and timed turns stay live.
        owner, before = f.ws_connection, changes()
        vehicle = f.drive
        f.ready = False
        f.drive = None
        trip = (8, True)
        walking(136)
        trip = (28, True)
        gps = walking(156)
        capture('gps-on-foot')
        tap(gps['gpsCanvas'])
        assert 'gpsConfirm' not in views(), 'Read-only walking opened an edit'
        f.drive = dict(vehicle, distance=492, bearing=31, vehicle_mps=7, road_m=676, turn_m=164)
        gps = screen('gpsFollow', 'gpsHeading', 'gpsVoice', text={'gpsSpeed': '25 km/h'},
                     absent=('gpsClear', 'gpsConfirm', 'gpsWorld', 'gpsRecenter'))
        assert 'Turn right' in gps['gpsHeading'].get('text') and '164 m' in gps['gpsHeading'].get('text')
        assert gps['gpsFollow'].get('content-desc') == 'Route overview'
        assert gps['gpsVoice'].get('enabled') == 'true'
        capture('gps-vehicle-entry')
        f.ready = True
        trip = (28, False)
        gps = screen('gpsClear', 'gpsFollow', text={'gpsSpeed': '25 km/h'})
        assert gps['gpsClear'].get('enabled') == 'true'
        assert f.ws_connection is owner and owner not in f.ws_closed and changes() == before
        print('Read-only GPS followed vehicle exit, walking and re-entry without losing the pin', flush=True)
        tap(gps['gpsClear'])
        card = screen('gpsConfirm', 'gpsCancel')
        assert card['gpsConfirm'].get('text') == 'Clear pin'
        confirm(card, 'clear')
        trip = None
        f.drive = None
        gps = screen('gpsHeading', 'gpsDone', absent=('gpsConfirm', 'gpsClear', 'gpsFollow'))
        assert gps['gpsHeading'].get('text') == 'Navigation'
        tap(gps['gpsDone'])
        idle = screen('standbyNavPill', 'standbyUnlock', 'status', absent=('driveInfo', 'standbyMiniMap'))
        assert idle['status'].get('text') == 'Slide to unlock', idle['status'].get('text')
        # No map polling is needed on idle standby after the route is cleared.
        requests = len(served)
        time.sleep(1.1)
        assert requests == len(served)
        assert not f.bad_auth and unlock_count() == 1
        assert [cmd['action'] for cmd in changes()] == ['set', 'clear'], changes()
        for path, command in f.events[start:]:
            assert path not in ('/api/touch', '/api/input', '/api/lock'), (path, command)
            if path == '/api/ws':
                assert command.get('t') != 'touch', command
        print('Camera hid GPS, stow restored standby and clear removed navigation without stray input',
              flush=True)
    except Exception:
        capture('standby-failure')
        raise
    finally:
        stop.set()
        worker.join(timeout=3)


if __name__ == '__main__':
    if not __debug__ or os.getenv('IFRUIT_TEST_BUNDLED_APK') != '1':
        raise SystemExit('Run with assertions and IFRUIT_TEST_BUNDLED_APK=1')
    e.main(exercise)
