"""Verify the signed APK downloads a single synthetic still on a new Android 36 AVD."""
import io
import json
import os
from pathlib import Path
import re
import shlex
import tempfile
import threading
import time
import urllib.request

from PIL import Image, ImageChops

import emulator as e
from camera_emulator import require_avd
from emulator import dialog_item, pair_standby, shell, tap, views, wait_for


def publish(local, data=None):
    url = local + ('/gps-map/clear' if data is None else '/gps-map')
    request = urllib.request.Request(url, method='POST', data=data, headers={
        'Origin': local, 'X-iFruit-Setup': '1', 'Content-Type': 'image/jpeg'})
    with urllib.request.urlopen(request, timeout=5) as response:
        assert response.status == 204


def marker(canvas):
    # No game pixels. Locate the saturated green rectangle on the synthetic
    # test card independently of the Android display density and grid lines.
    image = Image.open(io.BytesIO(e.screen_png())).crop(canvas).convert('RGB')
    red, green, blue = image.split()
    mask = ImageChops.subtract(green, ImageChops.lighter(red, blue)).point(lambda d: 255 if d > 120 else 0)
    # The marker is north of the vehicle. Ignore the lower half, where the
    # system's removal toast includes a small coloured app icon.
    return mask.crop((0, 0, mask.width, mask.height // 2)).getbbox()


def check_close_zoom(canvas, metres):
    # The red patch is five source pixels northwest of the capture point.
    # Probe its inner square, away from the live arrow and eastbound route.
    image = Image.open(io.BytesIO(e.screen_png())).crop(canvas).convert('RGB')
    step = min(image.size) * metres / (680 * 150)
    x, y = image.width / 2, image.height / 2
    patch = image.crop((x - 5.5 * step, y - 5.5 * step, x - 4.5 * step, y - 4.5 * step))
    red, green, blue = patch.split()
    counts = ImageChops.subtract(red, ImageChops.lighter(green, blue)).histogram()
    # A translucent tint and a few grid lines are fine. An opaque marker
    # scaled to the full image hides the entire patch at this zoom.
    visible = sum(counts[61:]) / sum(counts)
    assert visible > .6, f'Capture marker obscured the road at 150 m zoom ({visible:.0%} red)'
    print(f'{metres} m map at 150 m zoom retained the red road patch ({visible:.0%} red)')


def exercise(f, port, code, local, apk):
    require_avd()
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm size 1080x2520')
    shell('wm dismiss-keyguard')
    pair_standby(f, local, apk)
    card = Image.new('RGB', (680, 680), (68, 74, 90))
    card.paste((0, 255, 0), (430, 190, 490, 250))
    card.paste((255, 0, 0), (332, 332, 338, 338))
    file = io.BytesIO()
    card.save(file, format='JPEG')
    publish(local, file.getvalue())
    # Complete the live phone to standby handoff before advertising GPS.
    e.push_json(f, dict(e.Fixture.status(f), t='status'))
    wait_for(lambda: 'standbySetup' in views())
    e.push_json(f, dict(e.Fixture.status(f), t='status', interactive_gps=True))

    end = threading.Event()
    interrupted = threading.Event()
    east = 0
    responses = []
    requests = []
    session = "fixture-one"
    pinned = True
    # One 16 by 32 m road at the southwest corner of the current 128 m tile.
    road = ('f' + '0' * 7) * 8 + '0' * 192

    def has_road(canvas, following=False):
        image = Image.open(io.BytesIO(e.screen_png())).crop(canvas).convert('RGB')
        # At (-345.25, 501.75), the centre of this patch is 30.75 m west, 101.75 m south.
        # Eastbound follow rotates the world counter-clockwise about the driver.
        if following:
            scale = min(image.size) / 540
            x = round(image.width / 2 + 101.75 * scale)
            y = round(image.height * .655 + 30.75 * scale)
        else:
            scale = min(image.size) / 1200
            x = round(image.width / 2 - 30.75 * scale)
            y = round(image.height / 2 + 101.75 * scale)
        return image.getpixel((x, y)) == (105, 122, 153)


    def drive():
        index = len(f.events)
        while not end.wait(.02):
            for path, command in f.events[index:]:
                index += 1
                if path != '/api/ws' or not isinstance(command, dict):
                    continue
                request = command.copy()
                tile = request.pop('roads', None)
                if request != {'t': 'gps', 'action': 'map', 'world': True}:
                    continue
                if interrupted.is_set():
                    e.push_json(f, dict(t='gps', revision=0))
                    continue
                reply = {}
                if tile is not None:
                    requests.append(tile)
                    reply['roads'] = [*tile, road if tile == [-3, 3] else '0' * 256]
                position = east
                if session == "fixture-driving" and tile == [-3, 3]:
                    position += 32
                responses.append(position)
                route = [[0, 0], [100 - position, 0], [100 - position, 70]] if pinned else []
                e.push_json(f, dict(t='gps', ttl_ms=1500, revision=len(responses),
                                    world=[-345.25 + position, 501.75], origin=session, offset=[position, 0], heading=90,
                                    route=route, pin=route[-1] if route else None,
                                    places=[], road_step=4, **reply))

    def open_map():
        start = len(responses)
        wait_for(lambda: 'standbyNavPill' in views())
        tap(views()['standbyGps'])
        wait_for(lambda: len(responses) >= start + 2)
        bounds = views()['gpsCanvas'].get('bounds')
        return tuple(map(int, re.findall(r'\d+', bounds)))

    def locate(canvas):
        box = marker(canvas)
        assert box, 'Downloaded pixels missing'
        return (box[0] + box[2]) / 2, (box[1] + box[3]) / 2

    thread = threading.Thread(target=drive, daemon=True)
    thread.start()
    try:
        canvas = open_map()
        assert not marker(canvas)
        ui = views()
        assert ui['gpsWorld'].get('text') == 'X -345   Y 502 m'
        assert ui['gpsFollow'].get('content-desc') == 'Route overview'
        wait_for(lambda: has_road(canvas, following=True))
        e.capture('gps-eastbound')
        # Removing the route restores north-up browsing. Alignment checks
        # below measure the same still relative to the vehicle at map centre.
        pinned = False
        wait_for(lambda: 'gpsFollow' not in views())
        wait_for(lambda: has_road(canvas))
        e.capture('gps-north-up')
        wait_for(lambda: len(requests) >= 3)
        assert requests[0] == [-3, 3] and requests.count([-3, 3]) == 1, requests
        print('One road sample rotated with the eastbound route, then returned southwest on clearing it')
        tap(views()['gpsDone'])
        canvas = open_map()
        wait_for(lambda: has_road(canvas))
        assert requests.count([-3, 3]) == 1, requests
        session = "fixture-two"
        wait_for(lambda: requests.count([-3, 3]) == 2)
        wait_for(lambda: has_road(canvas))
        print('Roads survived Done and reopened GPS, then refreshed on game change')
        tap(views()['gpsMap'])
        dialog_item('Download')
        wait_for(lambda: 'gpsAlignUse' in views())
        tap(views()['gpsAlignUse'])
        wait_for(lambda: 'gpsMap' in views())
        x, y = locate(canvas)
        publish(local)
        print('Downloaded the approved test card and removed the PC copy')

        for east in (20, 40, 60, 80):
            wait_for(lambda: responses[-1] == east)
        time.sleep(.4)
        assert views()['gpsWorld'].get('text') == 'X -265   Y 502 m'
        x2, y2 = locate(canvas)
        side = min(canvas[2] - canvas[0], canvas[3] - canvas[1])
        # A 680 m still opens at the next standard zoom level, 600 m.
        assert abs(x - x2 - 80 * side / 600) < 5 and abs(y - y2) < 5, (x, y, x2, y2)
        print('80 m east moved the downloaded pixels %.1f px west' % (x - x2))

        # Repeated unavailable frames may never restart the retention timer.
        interrupted.set()
        wait_for(lambda: views()['gpsHeading'].get('text') == 'GPS interrupted')
        ui = views()
        assert 'gpsWorld' not in ui and 'gpsSpeed' not in ui
        for action in ('gpsMap', 'gpsIn', 'gpsOut', 'gpsVoice', 'gpsPlaces'):
            assert ui[action].get('enabled') == 'false', action
        assert marker(canvas), 'The last approved map disappeared on the first missing fix'
        e.capture('gps-interrupted')
        wait_for(lambda: not marker(canvas), timeout=9)
        assert views()['gpsInstruction'].get('text') == 'Waiting for the game…'
        interrupted.clear()
        wait_for(lambda: marker(canvas))
        assert views()['gpsMap'].get('enabled') == 'true'
        print('Invalid frames retained a labelled map, expired it once, then restored alignment on recovery')
        tap(views()['gpsDone'])
        canvas = open_map()
        x3, y3 = locate(canvas)
        assert abs(x3 - x2) < 5 and abs(y3 - y2) < 5

        # Reuse the same downloaded still. Recenter before adjusting it and
        # hold the vehicle there through the zoom and removal checks.
        east = 0
        wait_for(lambda: responses[-2:] == [0, 0])
        tap(views()['gpsMap'])
        dialog_item('Adjust width')
        wait_for(lambda: 'gpsAlignScale' in views())
        bounds = views()['gpsAlignScale'].get('bounds')
        left, top, right, bottom = map(int, re.findall(r'\d+', bounds))
        shell('input', 'tap', left + (right - left) * 7 // 10, (top + bottom) // 2)
        ui = views()
        metres = int(re.search(r'(\d+) m', ui['gpsAlignWidth'].get('text'))[1])
        assert 5000 <= metres <= 7600, metres
        tap(ui['gpsAlignUse'])
        wait_for(lambda: 'gpsIn' in views())
        ui = views()
        for _ in range(2):  # 600 -> 300 -> 150 metres
            tap(ui['gpsIn'])
            time.sleep(.25)
        time.sleep(.4)
        check_close_zoom(canvas, metres)
        # Bring the original green marker back into view so Forget still
        # has to remove a visibly present image.
        for _ in range(5):
            tap(ui['gpsOut'])
            time.sleep(.25)
        wait_for(lambda: marker(canvas))
        tap(views()['gpsMap'])
        dialog_item('Forget map')
        wait_for(lambda: 'gpsMap' in views())
        wait_for(lambda: not marker(canvas))
        tap(views()['gpsDone'])
        canvas = open_map()
        assert not marker(canvas) and not f.bad_auth
        print('GPS reopened with the same alignment, then stayed clear after Forget map')
        previous = requests.count([-3, 3])
        session = "fixture-driving"
        wait_for(lambda: requests.count([-3, 3]) > previous)
        start = len(requests) - 1 - requests[::-1].index([-3, 3])
        wait_for(lambda: len(requests) > start + 1)
        assert requests[start + 1] == [-2, 3], requests[start:]
        print("Driving east prioritised the next eastern block over the closer northern block")
        # A legacy host omits map_bounds. Keep the manual 19.2 km view and
        # the direct map-download flow exercised above.
        ui = views()
        for _ in range(4):
            tap(ui['gpsOut'])
            time.sleep(.25)
        wait_for(lambda: '19.2 km' in views()['gpsScale'].get('text'))
        assert 'gpsRecenter' not in views()
    finally:
        end.set()
        thread.join(timeout=3)


def check_requests(log):
    count = log.count('test:gps-map-request')
    assert count == 1, f'Expected one map download, saw {count}'
    print('The relay handled exactly one GPS image request')


if __name__ == '__main__':
    if not __debug__ or os.getenv('IFRUIT_TEST_BUNDLED_APK') != '1':
        raise SystemExit('Run with assertions and IFRUIT_TEST_BUNDLED_APK=1')
    # A Go build overlay counts calls in the temporary relay only. No new
    # logging, flags or test endpoints in the distributed relay or client.
    with tempfile.TemporaryDirectory() as tmp:
        source = e.ROOT / 'pengvin/ifruit-companion/native/gps_map.go'
        handler = 'func (s *relay) sendGPSMap(w http.ResponseWriter, r *http.Request) {'
        text = source.read_text()
        assert text.count(handler) == 1
        instrumented = Path(tmp) / source.name
        instrumented.write_text(text.replace(handler, handler + '\n\tprintln("test:gps-map-request")'))
        overlay = Path(tmp) / 'overlay.json'
        overlay.write_text(json.dumps({'Replace': {str(source): str(instrumented)}}))
        os.environ['GOFLAGS'] = (os.getenv('GOFLAGS', '') + ' ' + shlex.quote('-overlay=' + str(overlay))).strip()
        e.main(exercise, check_log=check_requests)
