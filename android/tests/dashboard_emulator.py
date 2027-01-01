"""Run the dashboard against synthetic vehicle status through a real disposable relay and AVD."""
import argparse
import os
import re
import socket
import threading
import time
import urllib.parse

from PIL import ImageChops

import emulator
from emulator import APP, adb, capture, posture, push_json, shell, tap, views, wait_for
from handset_emulator import ids, setup_control


ACTIONS = ('standbyShare', 'standbyMessages', 'standbyGallery', 'standbySetup')


def check_actions(ui, density, image, *, split=False):
    """Check rendered controls as well as the accessibility tree."""
    scale = density / 160
    boxes = []
    for key in ACTIONS:
        node = ui[key]
        assert node.get('clickable') == 'true' and node.get('enabled') == 'true', key
        left, top, right, bottom = map(int, re.findall(r'\d+', node.get('bounds')))
        width, height = right - left, bottom - top
        assert min(width, height) >= round(48 * scale), (key, width, height)
        assert 0 <= left < right <= image.width and 0 <= top < bottom <= image.height
        assert all(right <= l or left >= r or bottom <= t or top >= b for l, t, r, b in boxes)
        boxes.append((left, top, right, bottom))
        # A visible tile can mask a clipped or missing label in a combined
        # bounding box. The dock leaves a gap between its icon and text.
        # The translucent rim can cross bright amber windows. Require white
        # glyphs and label strokes in all three channels to exclude the skyline.
        red, green, blue = image.crop(boxes[-1]).convert('RGB').split()
        white = ImageChops.darker(red, ImageChops.darker(green, blue))
        mask = white.point(lambda x: 255 if x > 198 else 0)
        rows = mask.getprojection()[1]
        ink = mask.getbbox()
        assert ink and 0 < ink[1] < ink[3] < height, (key, ink)
        gap = max((i for i in range(ink[1], ink[3]) if not rows[i]), default=-1)
        assert gap > 0, (key, ink, 'missing dock icon or label')
        icon = mask.crop((0, 0, width, gap)).getbbox()
        label = mask.crop((0, gap, width, height)).getbbox()
        assert icon and min(icon[2] - icon[0], icon[3] - icon[1]) > 10 * scale, (key, icon)
        assert label and label[2] - label[0] > 24 * scale, (key, label)
        assert 7 * scale < label[3] - label[1] < 32 * scale, (key, label)
    if split:
        assert max(t for _, t, _, _ in boxes) < min(b for _, _, _, b in boxes), boxes
        middle = image.width / 2
        assert sum(r <= middle - 8 * scale for _, _, r, _ in boxes) == 2, boxes
        assert sum(l >= middle + 8 * scale for l, _, _, _ in boxes) == 2, boxes
    return boxes


def drive_card():
    # Read only the active navigation notification from the disposable app.
    keys = [key for key in shell('cmd notification list').splitlines()
            if key.startswith(f'0|{APP}|804|')]
    if not keys:
        return ''
    key, = keys
    card = shell('cmd notification get ' + repr(key))
    return next((line.strip() for line in card.splitlines() if 'android.text=' in line), '')


def check_reroute(f):
    # No subsequent reading should be required to deliver the latest turn.
    def send(turn, metres=0, lifetime=3400):
        data = dict(vehicle=bool(turn), distance=560, bearing=168, vehicle_mps=20,
                    road_m=1718, turn=turn, turn_m=metres, remaining_ms=lifetime)
        for connection in f.ws_connections.copy():
            if connection not in f.ws_closed:
                push_json(f, dict(t='status', ok=True, game_hooked=True, phone_visible=False,
                                  viewer=False, ws=True, batch_input=True, standby_notices=True,
                                  drive=data), connection)

    def burst():
        sent = time.monotonic()
        send('right', 494)
        wait_for(lambda: 'Turn right in 494 m' in drive_card(), timeout=2)
        send('left', 210)
        send('keep_left', 140)
        assert time.monotonic() - sent < .9, 'failed to exercise notification throttle'

    burst()
    wait_for(lambda: 'Keep left in 140 m' in drive_card(), timeout=2)
    print('Last turn reached notification without a further status', flush=True)
    send('')
    wait_for(lambda: '804' not in ids())
    burst()
    send('')
    wait_for(lambda: '804' not in ids())
    time.sleep(1.2)
    assert not drive_card(), 'vehicle exit revived a queued instruction'
    burst()
    send('left', 120, lifetime=250)
    wait_for(lambda: '804' not in ids())
    time.sleep(1.2)
    assert not drive_card(), 'expired instruction revived a queued notification'
    print('Vehicle exit and expiry cancelled pending navigation', flush=True)

    # Switch units without another game report. The cached fix must keep
    # its original deadline and both surfaces must show the same units.
    send('right', 494)
    wait_for(lambda: 'Turn right in 494 m' in drive_card(), timeout=2)
    wait_for(lambda: 'driveInfo' in views())
    send('right', 494)
    dashboard = views()['driveInfo']
    send('right', 494)
    tap(dashboard)
    wait_for(lambda: 'Turn right in 0.31 mi' in drive_card(), timeout=2)
    tap(dashboard)
    wait_for(lambda: 'Turn right in 494 m' in drive_card(), timeout=2)
    wait_for(lambda: '804' not in ids())
    print('Miles and kilometres updated without another status', flush=True)


def exercise(f, port, code, local, apk, *, fold=False, large_text=False):
    shell('settings put secure immersive_mode_confirmations confirmed')
    if fold:
        shell('wm density 420')
        posture(False)
    else:
        shell('wm size 1080x2520')
    shell('wm dismiss-keyguard')
    adb('install', '--no-incremental', '-r', apk)
    adb('reverse', 'tcp:' + port, 'tcp:' + port)
    shell(f'pm grant {APP} android.permission.POST_NOTIFICATIONS')
    link = 'ifruit://pair?host=' + urllib.parse.quote('http://127.0.0.1:' + port, safe='') + '&code=' + code
    shell('am', 'start', '-W', '-a', 'android.intent.action.VIEW',
          '-c', 'android.intent.category.BROWSABLE', '-d', "'" + link + "'")

    def stow():
        if f.ws:
            wait_for(lambda: len(f.ws_connections) - len(f.ws_closed) == 2, timeout=18)
            f.visible = f.viewer = False
            for connection in f.ws_connections.copy():
                if connection not in f.ws_closed:
                    push_json(f, dict(emulator.Fixture.status(f), t='status'), connection)
        else:
            wait_for(lambda: len(f.polls) >= 3, timeout=18)
            f.visible = False
        try:
            wait_for(lambda: 'standbySetup' in views(), timeout=15)
        except AssertionError:
            capture('stow-failure')
            print('Stow failed', sorted(views()), [path for path, args in f.events][-8:])
            raise

    wait_for(lambda: 'connectBtn' in views())
    tap(views()['connectBtn'])
    stow()
    tap(views()['standbySetup'])
    tap(setup_control('chkHandset'))
    assert views()['chkHandset'].get('checked') == 'true'
    f.ws = f.standby_notices = large_text
    f.visible = True
    f.polls.clear()
    tap(setup_control('connectBtn', up=True))
    wait_for(lambda: '801' in ids() and f.upgrades > 0, timeout=20)
    stow()
    assert 'driveInfo' not in views()

    if fold:
        check_reroute(f)
    hooked = True
    data = dict(vehicle=True, distance=1550, bearing=45, ground_mps=20, remaining_ms=3000)
    stop = threading.Event()
    call = None

    def send():
        while not stop.wait(.45):
            # Standby UI and notification service subscribe independently.
            status = dict(t='status', ok=True, game_hooked=hooked, phone_visible=False,
                          viewer=False, ws=True, batch_input=True, standby_notices=True,
                          drive=data, phone_call=call)
            for connection in f.ws_connections.copy():
                if connection not in f.ws_closed:
                    try:
                        push_json(f, status, connection)
                    except OSError:
                        pass  # Configuration changes can replace the reader.

    def panel(contains, name, expect=None):
        time.sleep(1.4)
        ui = views()
        capture(name)
        assert 'driveInfo' in ui and 'standbySetup' in ui, sorted(ui)
        description = ui['driveInfo'].get('content-desc', '')
        assert contains in description, description
        def bounds(node):
            return list(map(int, re.findall(r'\d+', ui[node].get('bounds'))))

        x, y, r, b = bounds('driveInfo')
        assert x > 0 and y >= 0 and r > x and b > y and b <= bounds('standbySetup')[1]
        assert '804' in ids()
        assert ui['driveInfo'].get('clickable') == 'true'
        if expect:
            assert bounds('standby')[2:] == list(expect), bounds('standby')
            assert shell('pidof ' + APP) == pid, 'process restarted on display change'
            # Inspect the pixels too. Accessibility can report text hidden by clipping.
            image = emulator.screenshot()
            crop = image.crop((x, y, r, b)).convert('L')
            width, height = crop.size
            def bright(start, end):
                return crop.crop((int(width*start), 10, int(width*end), height-10)).getextrema()[1]
            assert bright(.06, .30) > 160 and bright(.72, .94) > 160, 'missing speed or guidance'
            if expect[0] == 1968:
                assert bright(.475, .525) < 128, 'instrument drawn over the middle of the display'
                assert bright(.56, .66) > 160, 'missing direction icon'
            else:
                assert bright(.36, .46) > 160, 'missing cover icon'
            density = int(re.findall(r'density: (\d+)', shell('wm density'))[-1])
            boxes = check_actions(ui, density, image, split=expect[0] == 1968)
            assert b < min(t for _, t, _, _ in boxes)

        print(name, description, (x, y, r, b), flush=True)

    pid = shell('pidof ' + APP)
    worker = threading.Thread(target=send, daemon=True)
    worker.start()
    try:
        panel('Estimated 72 kilometres per hour. Direct to waypoint, Ahead right, 1.6 km', 'cover')
        # Losing phone controls on the move must not hide a fresh vehicle fix.
        hooked = False
        data = dict(vehicle=True, distance=129, bearing=30, vehicle_mps=19.312,
                    road_m=426, turn='right', turn_m=109, remaining_ms=2700)
        panel('70 kilometres per hour. Turn right in 109 m · 426 m remaining', 'moving')
        data = dict(vehicle=True, vehicle_mps=19.312)
        wait_for(lambda: '804' not in ids())
        assert 'driveInfo' not in views()
        hooked = True
        data = dict(vehicle=True, distance=560, bearing=168, ground_mps=11, vehicle_mps=20,
                    road_m=1718, turn='right', turn_m=494, remaining_ms=3000)
        panel('72 kilometres per hour. Turn right in 494 m · 1.7 km remaining', 'route-cover')
        tap(views()['driveInfo'])
        panel('45 miles per hour. Turn right in 0.31 mi · 1.07 mi remaining', 'miles')
        if fold:
            before = len(f.events)
            changes = [('keep_left', 140, 'Keep left in 459 ft'),
                       ('right', 90, 'Turn right in 295 ft'),
                       ('left', 494, 'Turn left in 0.31 mi')]
            for i, (turn, metres, expected) in enumerate(changes):
                opened = i % 2 == 0
                data = dict(data, turn=turn, turn_m=metres)
                size = posture(opened)
                panel('45 miles per hour. ' + expected + ' · 1.07 mi remaining',
                      'open-' + str(i) if opened else 'closed-' + str(i), size)
                card = drive_card()
                assert expected in card, card
            assert all(path not in ('/api/touch', '/api/input', '/api/unlock') for path, _ in f.events[before:])
        else:
            shell('wm size 1968x2184')
            panel('Turn right in 0.31 mi · 1.07 mi remaining', 'inner')
        tap(views()['driveInfo'])
        data = dict(vehicle=True, distance=1210, bearing=-31, vehicle_mps=0,
                    road_m=1840, turn='left', turn_m=343, remaining_ms=3000)
        panel('Turn left in 343 m · 1.8 km remaining', 'route-changed')
        if fold:
            posture(False)
            data = dict(vehicle=True, distance=920, bearing=151, vehicle_mps=31,
                        road_m=1410, turn='keep_right', turn_m=135, remaining_ms=3000)
            panel('Keep right in 135 m · 1.4 km remaining', 'keep-right', (1080, 2520))
            shell('wm density 480')
            data = dict(vehicle=True, distance=780, bearing=-92, vehicle_mps=17,
                        road_m=1230, turn='u_turn', turn_m=48, remaining_ms=3000)
            panel('U-turn in 48 m · 1.2 km remaining', 'u-turn', (1080, 2520))
            shell('wm density 420')
        data = dict(vehicle=True, distance=1210, bearing=-31, road_m=1840,
                    turn='keep_left', turn_m=5300, remaining_ms=3000)
        panel('Follow route · 1.8 km remaining', 'no-turn')
        data = dict(vehicle=True, distance=256, bearing=-90, ground_mps=5, remaining_ms=3000)
        panel('Left, 256 m', 'rerouted')
        data = dict(vehicle=False)
        wait_for(lambda: '804' not in ids())
        assert 'driveInfo' not in views()
        data = dict(vehicle=True, distance=120, bearing=180, ground_mps=10, remaining_ms=0)
        time.sleep(1)
        assert '804' not in ids() and 'driveInfo' not in views()
        data = dict(vehicle=True, distance=120, bearing=180, ground_mps=10, remaining_ms=3000)
        panel('Behind, 120 m', 'reentered')
        shell('wm size 2184x1080')
        data = dict(vehicle=True, distance=20, bearing=45, ground_mps=0)
        panel('At waypoint', 'landscape')
        data = dict(vehicle=True)
        panel('Speed unavailable. Set a waypoint', 'legacy')
        if large_text:
            data = dict(vehicle=True, vehicle_mps=31.3, distance=15680, bearing=-31,
                        road_m=38430, turn='keep_right', turn_m=435, remaining_ms=3000)
            before = len(f.events)
            shell('settings put system font_scale 2.0')
            for name, size, density, split in (
                    ('cover', '1080x2520', 480, False), ('narrow', '960x1450', 480, False),
                    ('inner', '1968x2184', 420, True), ('short', '2160x840', 480, True),
                    ('back', '1080x2520', 420, False)):
                shell(f'wm size {size}; wm density {density}')
                time.sleep(3)
                ui = views()
                image = emulator.screenshot()
                capture('large-' + name)
                assert image.size == tuple(map(int, size.split('x'))), (name, image.size)
                assert 'Keep right in 435 m · 38.4 km remaining' in ui['driveInfo'].get('content-desc', '')
                assert '804' in ids()
                boxes = check_actions(ui, density, image, split=split)
                x, y, r, b = map(int, re.findall(r'\d+', ui['driveInfo'].get('bounds')))
                assert b < min(top for _, top, _, _ in boxes)
                if name in ('cover', 'narrow'):
                    # The final word of the long route detail occupies a second line.
                    crop = image.crop((x, y, r, b)).convert('L')
                    w, h = crop.size
                    assert h >= round(160 * density / 160)
                    for a, z in ((.64, .72), (.84, .92)):
                        line = crop.crop((int(.7*w), int(a*h), int(.94*w), int(z*h)))
                        assert line.getextrema()[1] > 180, name
                print('Large text', name, boxes, flush=True)
            # A simulated bottom cutout must leave all actions above it.
            # emulator.main creates a fresh AVD and refuses an occupied port.
            overlay = 'com.android.internal.display.cutout.emulation.double'
            shell('cmd overlay enable --user 0 ' + overlay)
            time.sleep(3)
            display = shell('dumpsys window displays')
            inset = re.search(r'mDisplayCutout=DisplayCutout\{insets=Rect\(0, (\d+) - 0, (\d+)\)', display)
            assert inset and int(inset[2]) > 0, 'Missing simulated bottom display cutout'
            ui = views()
            image = emulator.screenshot()
            boxes = check_actions(ui, 420, image)
            assert max(b for _, _, _, b in boxes) <= image.height - int(inset[2]), boxes
            capture('large-cutout')
            print('Cutout insets', inset[1], inset[2], 'actions', boxes, flush=True)
            call = dict(id=221, revision=1, phase='ringing', name='Harbor', remaining_ms=1600)
            wait_for(lambda: '802' in ids() and 'callAnswer' in views())
            incoming = views()
            assert 'driveInfo' not in incoming
            for key in ('callAnswer', 'callDecline'):
                _, top, _, bottom = map(int, re.findall(r'\d+', incoming[key].get('bounds')))
                assert bottom - top >= 126 and bottom <= min(b[1] for b in boxes)
            capture('large-call')
            call = None
            wait_for(lambda: '802' not in ids() and 'driveInfo' in views())
            ui = views()
            assert 'Keep right in 435 m' in ui['driveInfo'].get('content-desc', '')
            assert not any(path in ('/api/touch', '/api/input', '/api/unlock') for path, _ in f.events[before:])
            assert not any(path == '/api/ws' and command.get('t') == 'phone_call'
                           for path, command in f.events[before:])
            print('Call notification and in-app controls cleared, guidance resumed', flush=True)
            tap(ui['driveInfo'])
            wait_for(lambda: 'miles per hour' in views()['driveInfo'].get('content-desc', ''))
            tap(views()['driveInfo'])
            wait_for(lambda: 'kilometres per hour' in views()['driveInfo'].get('content-desc', ''))
    finally:
        stop.set()
        worker.join(2)
    wait_for(lambda: '804' not in ids())
    assert 'driveInfo' not in views(), 'stale guidance remained'
    print('Expired driving data cleared on standby and in notifications', flush=True)


def check_prompt(ui, actions, image, density):
    assert 'driveInfo' not in ui
    scale = density / 160
    right = 0
    for key in actions:
        node = ui[key]
        assert node.get('clickable') == 'true' and node.get('enabled') == 'true'
        box = list(map(int, re.findall(r'-?\d+', node.get('bounds'))))
        x, y, r, b = box
        assert right <= x < r <= image.width and 0 <= y < b <= image.height, (key, box)
        assert min(r - x, b - y) >= round(48 * scale), (key, box)
        # Accept has dark text on lavender. Ignore rounded corners where
        # the underlying card could otherwise be mistaken for its label.
        crop = image.crop(box).convert('L')
        if key == 'offerAccept':
            margin = crop.width // 4
            crop = crop.crop((margin, 4, crop.width - margin, crop.height - 4))
            label = crop.point(lambda x: 255 if x < 90 else 0).getbbox()
        else:
            label = crop.point(lambda x: 255 if x > 210 else 0).getbbox()
        assert label and label[2] - label[0] > 20 * scale and label[3] - label[1] > 7 * scale, (key, label)
        assert 0 < label[1] < label[3] < crop.height, (key, label)
        right = r


def compact_prompts(f, panel, no_service):
    """Push call and message interruptions through the one foreground socket."""
    shell('settings put system font_scale 2.0')
    for i, size in enumerate(('960x840', '1080x960', '1728x930')):
        shell(f'wm size {size}; wm density 480')
        time.sleep(2)
        panel('Turn right in 494 m')
        screen = emulator.screenshot()
        assert screen.size == tuple(map(int, size.split('x')))
        capture('compact-route-' + size)
        ui = views()
        boxes = check_actions(ui, 480, screen, split=i == 2)
        # Bounds can extend below a clipping parent. Check vertical ink
        # alignment too, since a partial first line is still visible there.
        for box in boxes:
            glyphs = screen.crop(box).convert('L').point(lambda x: 255 if x > 198 else 0).getbbox()
            assert glyphs and abs(glyphs[1] + glyphs[3] - (box[3] - box[1])) < 36, (box, glyphs)
        bottom = int(re.findall(r'\d+', ui['driveInfo'].get('bounds'))[-1])
        assert bottom < min(y for _, y, _, _ in boxes)
        assert not f.events, f.events
        f.live_prompt = dict(phone_call=dict(id=311+i, revision=1, phase='ringing',
                                             name='Harbor', remaining_ms=1600))
        wait_for(lambda: 'callName' in views())
        capture('compact-call-' + size)
        ui = views()
        check_prompt(ui, ('callDecline', 'callAnswer'), emulator.screenshot(), 480)
        assert ui['callPhase'].get('text') == 'Incoming call'
        tap(ui['callDecline'])
        wait_for(lambda: f.events)
        assert f.events == [('/api/ws', dict(t='phone_call', call_id=311+i, revision=1, action='decline'))], f.events
        f.events.clear()
        f.live_prompt = dict(phone_offer=dict(id=411+i, revision=1, app='TRAP', name='María',
                                              body='Meet at the marina?', seconds=42, remaining_ms=1300))
        wait_for(lambda: 'offerName' in views())
        capture('compact-offer-' + size)
        ui = views()
        check_prompt(ui, ('offerDecline', 'offerLater', 'offerAccept'), emulator.screenshot(), 480)
        assert 'offerBody' in ui and ui['offerTime'].get('text') == '42s left'
        tap(ui['offerLater'])
        wait_for(lambda: f.events)
        f.live_prompt = {}
        panel('Turn right in 494 m')
        assert f.events == [('/api/ws', dict(t='phone_offer', offer_id=411+i, revision=1, action='later'))], f.events
        f.events.clear()
        print('Route, call, offer and resumed guidance', size, flush=True)
    shell('wm density 420')
    posture(True)
    panel('Turn right in 494 m')
    check_actions(views(), 420, emulator.screenshot(), split=True)
    no_service()
    assert not f.events


def waiting(f, port, code, local, apk):
    """Open directly onto a paused game map with fresh authenticated status."""
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm density 420')
    posture(False)
    shell('wm dismiss-keyguard')
    adb('install', '--no-incremental', '-r', apk)
    adb('reverse', 'tcp:' + port, 'tcp:' + port)
    permission = 'android.permission.POST_NOTIFICATIONS'
    shell('pm set-permission-flags', APP, permission, 'user-fixed')
    f.ws = f.drive_dashboard = f.standby_notices = f.viewer = True
    f.ready = f.visible = False
    parked = dict(vehicle=True, vehicle_mps=0, remaining_ms=3000)
    f.drive = parked
    shell('am', 'start', '-W', '-n', APP + '/.MainActivity', '--es', 'host',
          'http://127.0.0.1:' + port, '--es', 'token', 'fixture-0123456789', '--es', 'pin', '1234')
    tap(views()['connectBtn'])
    wait_for(lambda: f.ws_connections, timeout=15)
    stop = threading.Event()

    pulse = threading.Event()

    def update():
        while not stop.wait(.35):
            if f.ws_connection not in f.ws_closed:
                try:
                    status = dict(emulator.Fixture.status(f), t='status')
                    if pulse.is_set():
                        # A single ready status between the two map-close transitions.
                        push_json(f, dict(status, game_hooked=True))
                        time.sleep(.15)
                        pulse.clear()
                    push_json(f, status)
                except OSError:
                    pass

    def panel(text):
        ui = views()
        assert ui['status'].get('text') == 'Waiting for the game…'
        assert not f.events and 'handle' not in ui, f.events
        if text:
            assert 'driveInfo' in ui, ('missing waiting dashboard', text)
            assert text in ui['driveInfo'].get('content-desc', ''), ui['driveInfo'].attrib
        else:
            assert 'driveInfo' not in ui
        return ui

    worker = threading.Thread(target=update, daemon=True)
    worker.start()
    try:
        wait_for(lambda: views()['status'].get('text') == 'Waiting for the game…')
        capture('waiting-map')
        panel('0 kilometres per hour. Set a waypoint')
        f.drive = dict(parked, distance=620, bearing=340, road_m=977, turn='left', turn_m=61)
        time.sleep(.7)
        route = panel('Turn left in 61 m')
        capture('waiting-turn')
        check_actions(route, 420, emulator.screenshot())
        tap(route['driveInfo'])
        panel('Turn left in 200 ft')
        f.drive = dict(vehicle=False)
        time.sleep(.7)
        panel(None)
        f.viewer = f.standby_notices = False
        f.drive = parked
        time.sleep(.7)
        panel('0 miles per hour. Set a waypoint')
        assert not f.bad_auth and f.upgrades == 1 and not ids()
        assert permission + ': granted=false' in shell('dumpsys package ' + APP)
        print('Fresh guidance during startup with and without a viewer, no wake or notification', flush=True)
        f.viewer = True
        pulse.set()
        wait_for(lambda: not pulse.is_set())
        time.sleep(.7)
        panel('0 miles per hour. Set a waypoint')
        print('Brief ready signal did not spend the wake', flush=True)
        f.ready = True
        wait_for(lambda: 'handle' in views(), timeout=18)
        assert 'driveInfo' not in views()
        assert [path for path, _ in f.events] == ['/api/unlock'], f.events
        print('One normal wake after controls returned, dashboard yielded to video', flush=True)
        f.ready = f.visible = False
        wait_for(lambda: 'standbySetup' in views())
        tap(views()['standbySetup'])
        dashboard = setup_control('chkDashboard')
        assert dashboard.get('checked') == 'true'
        tap(dashboard)
        f.events.clear()
        tap(setup_control('connectBtn', up=True))
        wait_for(lambda: views()['status'].get('text') == 'Waiting for the game…')
        panel(None)
        assert f.drive == parked and f.ws_connection not in f.ws_closed
        print('Dashboard opt-out honored during a new wait', flush=True)
    finally:
        stop.set()
        worker.join(2)


def foreground(f, port, code, local, apk, *, compact=False):
    """No notification grant, foreground service, second connection or wake input."""
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm density 420')
    posture(False)
    shell('wm dismiss-keyguard')
    previous = os.getenv('IFRUIT_UPGRADE_FROM')
    adb('install', '--no-incremental', '-r', previous or apk)
    adb('reverse', 'tcp:' + port, 'tcp:' + port)
    permission = 'android.permission.POST_NOTIFICATIONS'
    shell('pm revoke', APP, permission)
    shell('pm set-permission-flags', APP, permission, 'user-fixed')
    launch = ['am', 'start', '-W', '-n', APP + '/.MainActivity']
    f.ws = f.viewer = f.drive_dashboard = True
    f.standby_notices = compact  # PengVIn prompts or Vodka dashboard only
    shell(*launch, '--es', 'host', 'http://127.0.0.1:' + port,
          '--es', 'token', 'fixture-0123456789', '--es', 'pin', '1234')

    assert setup_control('chkHandset').get('checked') == 'false'
    assert setup_control('chkDashboard').get('checked') == 'true'
    tap(setup_control('connectBtn', up=True))

    def connected():
        return f.ws_connections and f.ws_connection not in f.ws_closed

    def stow():
        wait_for(lambda: connected() and 'handle' in views(), timeout=18)
        f.visible = f.viewer = False
        push_json(f, dict(emulator.Fixture.status(f), t='status'))
        wait_for(lambda: 'standbySetup' in views())

    def no_service():
        assert not ids()
        assert 'HandsetService' not in shell('dumpsys activity services ' + APP)
        assert permission + ': granted=false' in shell('dumpsys package ' + APP)

    stow()
    no_service()
    assert 'driveInfo' not in views()
    assert f.upgrades == 1 and connected()
    f.events.clear()
    streams = f.streams
    route = dict(vehicle=True, distance=560, bearing=168, vehicle_mps=20,
                 road_m=1718, turn='right', turn_m=494, remaining_ms=3000)
    f.drive = route
    stop = threading.Event()

    def send():
        while not stop.wait(.35):
            if connected() and f.drive is not None:
                try:
                    push_json(f, dict(emulator.Fixture.status(f), t='status'))
                except OSError:
                    pass

    def panel(text):
        def ready():
            node = views().get('driveInfo')
            return node is not None and text in node.get('content-desc', '')
        wait_for(ready, timeout=15)
        no_service()
        assert len(f.ws_connections) - len(f.ws_closed) == 1

    worker = threading.Thread(target=send, daemon=True)
    worker.start()
    try:
        if previous:
            panel('Turn right in 494 m')
            tap(views()['driveInfo'])
            panel('45 miles per hour. Turn right in 0.31 mi')
            f.drive = None
            shell('am', 'force-stop', APP)
            wait_for(lambda: not connected())
            adb('install', '--no-incremental', '-r', apk)
            f.visible = f.viewer = True
            shell(*launch)  # No pairing extras on the upgraded app.
            stow()
            f.drive = route
            panel('45 miles per hour. Turn right in 0.31 mi')
            assert not f.bad_auth and not f.events, f.events
            tap(views()['driveInfo'])
            panel('Turn right in 494 m')
            streams = f.streams
            print('Signed upgrade retained pairing, notification denial and miles', flush=True)
        if compact:
            compact_prompts(f, panel, no_service)
            return
        panel('Turn right in 494 m')
        tap(views()['driveInfo'])
        for opened in (True, False):
            posture(opened)
            panel('45 miles per hour. Turn right in 0.31 mi')
            check_actions(views(), 420, emulator.screenshot(), split=opened)
        print('Vodka standby kept guidance across a simulated fold with notifications denied', flush=True)
        # Slide to unlock with the game phone hidden and no viewer. The host
        # can still provide live guidance even though it cannot show video.
        assert not f.visible and not f.viewer
        slider = views()['standbyUnlock']
        x, y, r, b = map(int, re.findall(r'\d+', slider.get('bounds')))
        shell('input', 'swipe', x + (r - x) // 10, (y+b)//2, r - (r - x)//10, (y+b)//2, 350)
        wait_for(lambda: f.streams > streams)
        f.drive = dict(route, turn='keep_right', turn_m=140)
        panel('Keep right in 459 ft')
        wait_for(lambda: views()['status'].get('text') == 'Slide to unlock')
        assert not f.events, f.events
        streams = f.streams
        print('Missing viewer returned to live guidance without a game command', flush=True)
        # Model a stalled downstream. A complete snapshot already in
        # flight can arrive *after* the dashboard has expired, before the
        # reply to the client's liveness check.
        old = f.ws_connection
        queued = dict(emulator.Fixture.status(f), t='status')
        f.hold_pongs = []
        f.drive = None
        time.sleep(3.45)
        push_json(f, queued, connection=old)
        held, f.hold_pongs = f.hold_pongs, None
        for peer, pong in held:
            assert peer is old
            peer.sendall(pong)
        ui = views()
        assert 'driveInfo' not in ui, ('expired turn returned from backlog', ui['driveInfo'].attrib)
        assert len(held) == 1 and len(held[0][1]) == 10  # Header and eight echoed bytes.
        assert connected() and old is f.ws_connection
        print('Expired direction stayed hidden when the backlog arrived before the pong', flush=True)
        f.drive = dict(route, turn='left', turn_m=90)
        panel('Turn left in 295 ft')
        # A completely unresponsive peer must give way to a new connection.
        f.hold_pongs = []
        f.drive = None
        wait_for(lambda: old in f.ws_closed and connected() and old is not f.ws_connection, timeout=8)
        assert f.hold_pongs and 'driveInfo' not in views()
        f.hold_pongs = None
        f.drive = dict(route, turn='right', turn_m=95)
        panel('Turn right in 312 ft')
        print('Silent peer replaced and fresh directions restored without pairing', flush=True)
        f.drive = None
        old = f.ws_connection
        old.shutdown(socket.SHUT_RDWR)
        wait_for(lambda: old in f.ws_closed and 'driveInfo' not in views())
        wait_for(connected, timeout=15)
        f.drive = dict(route, turn='keep_left', turn_m=140)
        panel('Keep left in 459 ft')
        f.drive = dict(route, distance=69, road_m=84, turn='', turn_m=0, vehicle_mps=7)
        panel('Follow route · 276 ft remaining')
        f.drive = dict(route, distance=29, road_m=32, turn='', turn_m=0, vehicle_mps=0)
        panel('0 miles per hour. At waypoint')
        print('Route progress and arrival restored in the original units', flush=True)
        f.drive = dict(vehicle=False)
        wait_for(lambda: 'driveInfo' not in views())
        assert f.streams == streams and not f.events
        print('No stale route after silence, disconnect, reroute or exit', flush=True)
        f.drive = route
        panel('Turn right in 0.31 mi')
        shell('input keyevent KEYCODE_HOME')
        wait_for(lambda: not connected())
        no_service()
        count = f.upgrades
        time.sleep(1)
        assert f.upgrades == count
        shell(*launch)
        panel('Turn right in 0.31 mi')
        assert f.streams == streams and not f.events
        print('Backgrounding closed the only socket and resuming restored standby', flush=True)
    finally:
        stop.set()
        worker.join(2)

    # PengVIn still listens for prompts when the dashboard is switched off.
    tap(views()['standbySetup'])
    tap(setup_control('chkDashboard'))
    f.standby_notices = f.visible = f.viewer = True
    tap(setup_control('connectBtn', up=True))
    stow()
    push_json(f, dict(emulator.Fixture.status(f), t='status', drive=route,
                      notice=dict(id=41, kind='sms', name='Marina', body='Ready', remaining_ms=9000)))
    wait_for(lambda: 'noticeCard' in views())
    assert 'driveInfo' not in views()
    no_service()
    print('PengVIn standby still displayed messages with the dashboard disabled', flush=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    variant = parser.add_mutually_exclusive_group()
    variant.add_argument('--large-text', action='store_true', help='exercise 200% text and touch bounds')
    variant.add_argument('--fold', action='store_true', help='exercise the disposable foldable AVD')
    variant.add_argument('--foreground', action='store_true', help='test without notification permission')
    variant.add_argument('--waiting', action='store_true', help='pair while game controls are unavailable')
    variant.add_argument('--compact', action='store_true', help='test prompts in short, narrow windows')
    args = parser.parse_args()
    if args.waiting:
        emulator.main(waiting, profile='pixel_9_pro_fold')
    elif args.compact:
        emulator.main(lambda *params: foreground(*params, compact=True), profile='pixel_9_pro_fold')
    elif args.foreground:
        emulator.main(foreground, profile='pixel_9_pro_fold')
    elif args.fold:
        emulator.main(lambda *params: exercise(*params, fold=True), profile='pixel_9_pro_fold')
    else:
        emulator.main(lambda *params: exercise(*params, large_text=args.large_text))
