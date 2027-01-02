"""Check the Settings layout and an in-progress draft across foldable postures."""
import re
import xml.etree.ElementTree as ET

from emulator import APP, ROOT, adb, capture, disposable_avd, posture, shell, tap, views, wait_for


def bounds(node):
    return tuple(map(int, re.findall(r'\d+', node.get('bounds'))))


def left(node):
    return bounds(node)[0]


def wide_settings():
    ui = views()
    return 'chkDashboard' in ui and left(ui['chkDashboard']) > left(ui['scanQrBtn'])


def assert_full_width(ui):
    form = bounds(ui['form'])
    viewport = bounds(ui['setup'])
    assert form[0::2] == viewport[0::2], f'Settings width {form} does not fill {viewport}'


def open_settings():
    shell('wm dismiss-keyguard')
    shell('settings put secure immersive_mode_confirmations confirmed')
    adb('install', '--no-incremental', '-r', ROOT / 'android/iFruitCompanion.apk')
    shell('am start -W -n ' + APP + '/.MainActivity')
    path = '/data/local/tmp/settings-onboarding.xml'
    shell('uiautomator dump ' + path)
    root = ET.fromstring(shell('cat ' + path))
    skip = next((node for node in root.iter('node') if node.get('text') == 'Skip all'), None)
    if skip is not None:
        tap(skip)
    wait_for(lambda: 'scanQrBtn' in views())


def exercise():
    posture(False)
    open_settings()
    folded = views()
    assert 'chkDashboard' not in folded, 'Driving settings already shown on the cover screen'
    capture('settings-folded')

    tap(folded['hostInput'])
    shell('input text settings-draft.invalid')
    shell('input keyevent KEYCODE_BACK')
    wait_for(lambda: views()['hostInput'].get('text') == 'settings-draft.invalid')
    tap(views()['chkLegacy'])
    wait_for(lambda: views()['chkLegacy'].get('checked') == 'true')

    posture(True)
    wait_for(lambda: 'chkDashboard' in views(), timeout=15)
    unfolded = views()
    assert left(unfolded['chkDashboard']) > left(unfolded['scanQrBtn'])
    assert unfolded['hostInput'].get('text') == 'settings-draft.invalid'
    assert unfolded['chkLegacy'].get('checked') == 'true'
    capture('settings-unfolded')

    posture(False)
    wait_for(lambda: 'scanQrBtn' in views() and 'chkDashboard' not in views(), timeout=15)
    refolded = views()
    assert refolded['scanQrBtn'].get('bounds') == folded['scanQrBtn'].get('bounds')
    assert refolded['hostInput'].get('text') == 'settings-draft.invalid'
    assert refolded['chkLegacy'].get('checked') == 'true'
    print('Settings uses one column folded and two unfolded, retaining the draft and switch state.')

    shell('wm user-rotation lock 1')
    wait_for(wide_settings, timeout=15)
    assert_full_width(views())
    capture('settings-cover-landscape')

    posture(True)
    wait_for(wide_settings, timeout=15)
    assert_full_width(views())
    capture('settings-inner-landscape')

    shell('wm user-rotation lock 0')
    wait_for(wide_settings, timeout=15)
    posture(False)
    wait_for(lambda: 'chkDashboard' not in views(), timeout=15)
    assert views()['hostInput'].get('text') == 'settings-draft.invalid'
    print('Landscape Settings fills the app width on both displays and returns to one column in cover portrait.')


if __name__ == '__main__':
    with disposable_avd('pixel_9_pro_fold'):
        exercise()
