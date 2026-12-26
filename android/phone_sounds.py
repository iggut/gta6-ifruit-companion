#!/usr/bin/env python3
"""Regenerate the original, one-shot iFruit UI effects. No source recordings."""
import argparse
import io
import math
import struct
import wave
from pathlib import Path

RATE = 24000
RAW = Path(__file__).resolve().parent / "res" / "raw"
# Duration (ms), gain, centre frequency (Hz), sweep (Hz), decay (ms).
EFFECTS = {
    "move": (38, .36, 1270, -460, 9),
    "select": (76, .46, 845, 610, 21),
    "back": (85, .42, 970, -740, 24),
    "message": (260, .55, 1330, 130, 78),
    "ring": (490, .50, 915, 60, 285),
    "end": (123, .47, 730, -390, 43),
    "ringback": (275, .40, 455, -8, 780),
    "pickup": (104, .52, 518, 446, 38),
}


def render(name, duration, gain, centre, sweep, decay):
    """A shaped transient over a swept resonator, with inharmonic glass overtones."""
    samples = []
    for i in range(duration * RATE // 1000):
        ms = i * 1000 / RATE
        phase = math.tau * (ms / 1000) * (centre + .5 * sweep * ms / duration)
        if name == "ringback":
            # One rounded line pulse, distinct from the pulsing incoming alert.
            envelope = min(1, ms / 10, (duration - ms) / 30) * math.exp(-ms / decay)
            wavelet = .8 * math.sin(phase) + .08 * math.sin(2 * phase)
        else:
            envelope = min(1, ms / 1.6, (duration - ms) / 6) * math.exp(-ms / decay)
            if name == "ring":
                envelope *= .18 + .82 * math.cos(math.pi * ms / 148) ** 2
            wavelet = (.64 * math.sin(phase) + .21 * math.sin(phase * 1.514)
                       + .15 * math.sin(phase * 2.731) * math.exp(-ms / 9))
        samples.append(round(32767 * gain * envelope * wavelet))
    data = io.BytesIO()
    with wave.open(data, "wb") as out:
        out.setparams((1, 2, RATE, 0, "NONE", "not compressed"))
        out.writeframes(struct.pack(f"<{len(samples)}h", *samples))
    return data.getvalue()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="verify committed audio without writing files")
    args = parser.parse_args()
    for name, params in EFFECTS.items():
        path = RAW / f"phone_{name}.wav"
        sound = render(name, *params)
        if args.check:
            if path.read_bytes() != sound:
                raise SystemExit(f"{path.name} differs from the generator")
        else:
            RAW.mkdir(exist_ok=True)
            path.write_bytes(sound)
