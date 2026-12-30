"""Sample an already open VISE menu without sending input or opening a viewer."""
import argparse
import csv
import math
import os
from pathlib import Path
import sys
import time


HEADER = ['elapsed_s', 'route_id', 'view_only', 'frames', 'menu_touch', 'tap_select']


def read_trace(path):
    def flag(value):
        if value not in ('True', 'False'):
            raise ValueError('Invalid control flag')
        return value == 'True'

    with path.open(newline='') as src:
        reader = csv.reader(src)
        if next(reader, None) != HEADER:
            raise ValueError('Expected menu availability counters')
        return [(float(t), int(route), int(view), int(frames), flag(menu), flag(select))
                for t, route, view, frames, menu, select in reader]


def sample(elapsed, status):
    if not all(status.get(k) is True for k in ('viewer', 'game_hooked', 'phone_visible')):
        raise ValueError('Keep the game, viewer and phone open throughout the sample')
    return (round(elapsed, 3), status['route_id'], int(status['view_only']),
            status['frames'], status['menu_touch'], status['tap_select'])


def analyze(rows, mode):
    """Count observed interruptions, without inferring input loss between polls."""
    if mode not in ('direct', 'select') or not rows:
        raise ValueError('Expected a menu mode and samples')
    interruptions = changes = blocked = 0
    max_gap = 0
    previous = None
    for row in rows:
        t, route, view_only, frames, menu, select = row
        if (not math.isfinite(t) or t < 0 or route <= 0 or frames <= 0
                or view_only not in (0, 1) or not isinstance(menu, bool) or menu == view_only
                or select is not (menu and mode == 'select')):
            raise ValueError('Unexpected menu state or invalid counters')
        if previous:
            gap = t - previous[0]
            if gap <= 0 or gap > 0.25 or frames < previous[3]:
                raise ValueError('Sampling gap, clock reversal or frame counter reset')
            max_gap = max(max_gap, gap)
            changes += route != previous[1]
        if view_only:
            blocked += 1
            if previous is None or not previous[2]:
                interruptions += 1
        previous = row
    if (rows[0][0] > .25 or not 14.75 <= rows[-1][0] <= 15.25
            or blocked == len(rows)):
        raise ValueError('Need a complete 15-second window with an interactive menu')
    return dict(samples=len(rows), view_only=blocked, interruptions=interruptions,
                route_changes=changes, frames=rows[-1][3] - rows[0][3],
                max_gap_ms=round(max_gap * 1000))


def record(port, config):
    # Restrict this probe to one explicit test relay. Never discover or pair a device.
    os.environ["IFRUIT_COMPANION_JSON"] = str(config)
    os.environ["IFRUIT_RELAY_URL"] = f"http://127.0.0.1:{port}"
    sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'pengvin/ifruit-companion/tests'))
    from e2e import Api
    api = Api()
    if not api.pick_base():
        raise ValueError('Test relay unavailable')
    rows = []
    start = time.monotonic()
    while time.monotonic() - start < 15:
        status = api.status()
        rows.append(sample(time.monotonic() - start, status))
        time.sleep(.045)
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('mode', choices=('direct', 'select'))
    parser.add_argument('trace', type=Path, help='CSV to read, or new file with --record')
    parser.add_argument('--record', type=Path, metavar='CONFIG',
                        help='Record from an isolated profile using its companion.json')
    parser.add_argument('--port', type=int, help='Test relay port on 127.0.0.1')
    args = parser.parse_args()
    if args.record is None:
        if args.port is not None:
            parser.error('--port requires --record')
        rows = read_trace(args.trace)
    else:
        if args.port is None or not 1 <= args.port <= 65535:
            parser.error('--record requires a valid --port')
        if args.trace.exists():
            parser.error('Choose a new file for recording')
        rows = record(args.port, args.record)
        with args.trace.open('x', newline='') as out:
            writer = csv.writer(out, lineterminator='\n')
            writer.writerow(HEADER)
            writer.writerows(rows)
    print(analyze(rows, args.mode))


if __name__ == '__main__':
    main()
