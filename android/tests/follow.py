"""Focused real APK + native relay test. Each run creates a disposable Android 16 AVD."""
import time

from emulator import APP, Fixture, HOME, adb, main, push_json, shell, tap, views, wait_for


def exercise(f, port, code, local, apk):
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm size 1080x3600')
    shell('wm dismiss-keyguard')
    adb('install', '--no-incremental', '-r', apk)
    adb('reverse', 'tcp:' + port, 'tcp:' + port)
    f.ws = f.standby_notices = True
    f.viewer = True
    f.frame_route = 1
    f.image = HOME[:2] + b'\xff\xef\x00\x10IFRT1:00000001' + HOME[2:]
    launch = ['am', 'start', '-W', '-n', APP + '/.MainActivity']
    shell(*launch, '--es', 'host', 'http://127.0.0.1:' + port,
          '--es', 'token', 'fixture-0123456789', '--es', 'pin', '1234')
    time.sleep(.8)
    screen = views()
    assert 'chkFollow' in screen, 'standby has no follow option'
    assert screen['chkFollow'].get('checked') == 'false'
    tap(screen['chkFollow'])
    screen = views()
    assert screen['chkVolumeShutter'].get('checked') == 'false'
    tap(screen['chkVolumeShutter'])
    assert views()['chkVolumeShutter'].get('checked') == 'true'
    tap(views()['connectBtn'])
    wait_for(lambda: f.upgrades == 1 and 'handle' in views())

    def push(**values):
        push_json(f, dict(Fixture.status(f), t='status', **values))

    def standby():
        return views().get('status', {}).get('text') == 'Slide to unlock'

    for port_name in ('PengVIn', 'Vodka'):
        f.visible = False
        push()
        wait_for(standby)
        count = f.streams
        f.viewer = False
        push()
        # Native calls can put a phone on screen. A call ending while the
        # phone stays visible must not start an unsolicited subscription.
        f.visible = True
        push(game_call=dict(id=17, name='Marina', remaining_ms=6000))
        push()
        time.sleep(.35)
        assert f.streams == count and standby()
        f.visible = False
        push()
        # A second client has the phone. Releasing its viewer while the
        # phone stays up must not count as opening the phone again.
        f.visible = True
        push(viewer=True)
        push()
        time.sleep(.5)
        assert f.streams == count and standby()
        f.visible = False
        push()
        f.visible = True
        push()
        wait_for(lambda: f.streams == count + 1)
        f.viewer = True
        push()
        wait_for(lambda: 'handle' in views())
        assert not f.events, ('follow injected input', f.events)
        print(port_name, 'game close and passive reopen passed', flush=True)
        f.camera = True
        push()
        wait_for(lambda: 'camPhoto' in views())
        shell('input keyevent --longpress KEYCODE_VOLUME_DOWN')
        wait_for(lambda: any(event.get('action') == 'take' for _, event in f.events))
        assert 'toastRetake' in views()
        shell('input keyevent KEYCODE_VOLUME_UP')
        time.sleep(.3)
        expected = dict(t='camera', action='take')
        if f.frame_route is not None:
            expected['route_id'] = f.frame_route
        assert [e for path, e in f.events if e.get('action') == 'take'] == [expected], f.events
        f.camera = False
        push()
        wait_for(lambda: 'handle' in views())
        f.events.clear()
        print(port_name, 'one shutter on hold, Save/Retake protected', flush=True)
        if port_name == 'PengVIn':
            # Simulate an older Vodka build without notices or route-stamped JPEGs.
            f.standby_notices, f.frame_route, f.image = False, None, HOME
            push()

    shell('input keyevent KEYCODE_HOME')
    wait_for(lambda: f.ws_connection in f.ws_closed)
    assert f.visible and not f.events, 'leaving a followed session must not stow the game phone'
    shell(*launch)
    wait_for(standby)
    assert f.streams == count + 1 and not f.bad_auth
    print('Android pause and resume left the game phone alone', flush=True)

    # Backgrounding before the initial status response must not lose the
    # previous authenticated standby subscription on the next resume.
    wait_for(lambda: f.ws_connection not in f.ws_closed)
    f.delay = 2
    f.visible = f.viewer = False
    push()
    f.visible = True
    push()
    wait_for(lambda: f.streams == count + 2)
    shell('input keyevent KEYCODE_HOME')
    wait_for(lambda: f.ws_connection in f.ws_closed)
    f.delay = 0
    shell(*launch)
    wait_for(standby)
    wait_for(lambda: f.ws_connection not in f.ws_closed)
    assert not f.events
    print('Early pause retained standby listening', flush=True)

    # Preserve who opened the phone across a confirmed PhoneComms interruption.
    f.standby_notices, f.frame_route = True, 77
    f.image = HOME[:2] + b'\xff\xef\x00\x10IFRT1:0000004D' + HOME[2:]
    f.visible = False
    push()
    f.visible = True
    push()
    wait_for(lambda: f.streams == count + 3)
    f.viewer = True
    push()
    wait_for(lambda: 'handle' in views())
    f.touch = False
    f.view_only = True
    f.live_prompt = dict(call_handoff=True)
    before = len(f.polls)
    push()
    wait_for(lambda: len(f.polls) > before)
    time.sleep(.4)
    f.viewer, f.live_prompt = False, {}
    for revision in range(1, 5):
        push(phone_call=dict(id=613, name='Marina', phase='connected',
                             revision=revision, remaining_ms=1300))
        time.sleep(.25)
    f.view_only = False
    f.frame_route = 78
    f.image = HOME[:2] + b'\xff\xef\x00\x10IFRT1:0000004E' + HOME[2:]
    push(ended_call_id=613)
    wait_for(lambda: f.streams == count + 4)
    f.viewer = True
    push()
    wait_for(lambda: 'handle' in views())
    shell('input keyevent KEYCODE_HOME')
    wait_for(lambda: f.ws_connection in f.ws_closed)
    time.sleep(.4)
    assert f.visible and not f.events, ('call return changed game ownership', f.events)
    print('Call return preserved the controller-opened phone', flush=True)


if __name__ == '__main__':
    main(exercise)
