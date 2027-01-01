"""Android story-call UI and silent IFCA playback via the real TLS relay on a disposable AVD."""
import struct
import threading
import time
import xml.etree.ElementTree as ET

import emulator as e
from camera_emulator import require_avd
from emulator import shell, tap, wait_for


def call_screen():
    xml = shell('uiautomator dump /data/local/tmp/story.xml >/dev/null 2>&1 '
                '&& cat /data/local/tmp/story.xml || true')
    if not xml:
        return {}
    return {n.get('text'): n for n in ET.fromstring(xml).iter('node')
            if n.get('package') == e.APP and n.get('text')}


def exercise(f, port, code, local, apk):
    require_avd()
    shell('settings put secure immersive_mode_confirmations confirmed')
    shell('wm dismiss-keyguard')
    e.pair_standby(f, local, apk)
    e.push_json(f, dict(e.Fixture.status(f), t='status'))
    wait_for(lambda: 'standbySetup' in e.views())
    end = threading.Event()
    state = {'id': 71, 'phase': 'ringing', 'routed': False, 'owned': False, 'pcm': False}

    def send():
        seq = 0
        last = 0
        while not end.wait(.02):
            now = time.monotonic()
            call = state.copy()
            if now - last > .20:
                last = now
                status = dict(e.Fixture.status(f), t='status', story_call_audio_supported=True)
                if call['phase']:
                    ring = call['phase'] == 'ringing'
                    status['story_call'] = {
                        'id': call['id'], 'revision': 3 if ring else 4, 'phase': call['phase'],
                        'remaining_ms': 2400, 'name': 'Fixture caller',
                        'audio_ready': True, 'audio_owned': call['owned'], 'audio_routed': call['routed'],
                        'can_answer': ring, 'can_decline': ring, 'can_hangup': not ring,
                    }
                e.push_json(f, status)
            if call['pcm']:
                packet = struct.pack('<4sIHH', b'IFCA', call['id'], seq, 0) + bytes(960)
                f.ws_connection.sendall(struct.pack('>BBH', 0x82, 126, len(packet)) + packet)
                seq = (seq + 1) & 65535

    def commands(action):
        return [command for path, command in f.events
                if path == '/api/ws' and command.get('t') == 'story_call'
                and command.get('action') == action]

    def press(text):
        def ready():
            node = call_screen().get(text)
            if node is None or node.get('enabled') != 'true':
                return False
            tap(node)
            return True
        wait_for(ready, timeout=10)

    worker = threading.Thread(target=send, daemon=True)
    worker.start()
    try:
        wait_for(lambda: commands('ready'))
        # A disabled button or missing route must never silently answer on PC.
        press('Speaker')
        press('Answer')
        wait_for(lambda: commands('answer'))
        assert commands('answer') == [dict(t='story_call', action='answer',
                                            call_id=71, revision=3, claim_audio=True)]
        time.sleep(.5)  # The game can send repeated ringing while input is pending.
        assert not commands('audio_ack') and not commands('audio_release')
        state.update(phase='connected', routed=True, owned=True, pcm=True)
        wait_for(lambda: len(commands('audio_ack')) >= 3)
        assert any('Speakerphone' in text for text in call_screen())
        print('Verified Answer, pending ring continuity and playback ACKs on speakerphone', flush=True)
        # The title accepts the input but keeps the conversation running.
        press('End')
        wait_for(lambda: len(commands('hangup')) == 1)
        seen = len(commands('audio_ack'))
        wait_for(lambda: len(commands('audio_ack')) >= seen + 5, timeout=4)
        assert not commands('audio_release') and not commands('pc_audio')
        assert len(commands('hangup')) == 1, 'hangup must not replay automatically'
        print('Verified continued playback through ignored End and retry timeout', flush=True)
        press('PC audio')
        wait_for(lambda: commands('pc_audio'))
        assert commands('pc_audio')[0]['route'] == 'pc'
        state.update(routed=False, owned=False, pcm=False)
        time.sleep(.6)
        press('Phone')
        wait_for(lambda: commands('audio_claim'))
        state.update(routed=True, owned=True, pcm=True)
        seen = len(commands('audio_ack'))
        wait_for(lambda: len(commands('audio_ack')) >= seen + 2)
        state.update(pcm=False)
        wait_for(lambda: commands('audio_release'), timeout=3)
        assert commands('audio_release')[-1]['call_id'] == 71
        state.update(routed=False, owned=False)
        print('Verified explicit PC/phone transfers and release on stalled playback', flush=True)
        press('End')
        wait_for(lambda: len(commands('hangup')) == 2)
        assert commands('hangup')[-1]['revision'] == 4
        state.update(phase=None)
        time.sleep(.6)
        state.update(id=72, phase='ringing')
        press('Decline')
        wait_for(lambda: commands('decline'))
        assert commands('decline')[-1]['call_id'] == 72
        state.update(phase=None)
        time.sleep(.6)
        state.update(id=73, phase='connected', routed=True, owned=False)
        wait_for(lambda: any('On another phone' in text for text in call_screen()))
        assert len(commands('audio_claim')) == 1
        assert all(cmd['call_id'] == 71 for cmd in commands('audio_ack'))
        assert not f.bad_auth
        print('Verified scoped Hang up, Decline and passive status for another receiver', flush=True)
    except Exception:
        print(shell('logcat -d -v brief -s iFruitStoryCall:W'), flush=True)
        raise
    finally:
        end.set()
        worker.join(timeout=3)


if __name__ == '__main__':
    e.main(exercise)
