"""Localize PengVIn Camera exits relative to Android taps and a separate viewer."""
import argparse
from bisect import bisect_left, bisect_right
import csv
import gzip
import json
from pathlib import Path

from control_archive import session
from control_clock import compare
from control_response import write

REQUEST, VALIDATED, TICK, PRESS, RELEASE, MODE, WATCH, PIXELS, COMPRESS, PUBLISH = range(1, 11)


def capture(folder, blocks):
    sessions = session(folder, 'pg', blocks)
    origin = int((folder / 'pg1.clock').read_text().split()[0])
    with (folder / 'points.csv').open() as stream:
        points = [[int(t) - origin, int(k), int(r), int(d), int(lost)]
                  for t, k, r, d, lost in csv.reader(stream)]
    pressure = []
    if (folder / 'pressure.csv').exists():
        with (folder / 'pressure.csv').open() as stream:
            pressure = [[int(r['start']) - origin, int(r['end']) - origin,
                         int(r['mem']), int(r['io'])] for r in csv.DictReader(stream)]
    return dict(blocks=sessions, points=points, pressure=pressure)


def stalls(samples, start, stop):
    # Outer bounds include time spent sampling counters on either side.
    left = bisect_right(samples, start, key=lambda row: row[1]) - 1
    right = bisect_left(samples, stop, key=lambda row: row[0])
    if left < 0 or right >= len(samples):
        return dict(covered_ms=None, memory_ms=None, io_ms=None)
    a, b = samples[left], samples[right]
    if start - a[0] > 75000 or b[1] - stop > 75000:
        return dict(covered_ms=None, memory_ms=None, io_ms=None)
    return dict(covered_ms=(b[1]-a[0])/1000, memory_ms=(b[2]-a[2])/1000,
                io_ms=(b[3]-a[3])/1000)


def analyze(data, *, include_status=False):
    blocks = data['blocks']
    timing = compare({'pg': blocks})
    trials = [t for block in blocks for t in block['taps']]
    receipts = [a for block in blocks for _, a in block['arrivals']]
    rows = []
    for i, request, mode, publish, stages, camera in exit_events(data, trials, receipts):
        trial, measurement, arrival = trials[i], timing[i], receipts[i]
        inbound = round(measurement['local_ms'] - (arrival - request) / 1000, 4)
        if inbound < -measurement['error_ms']:
            raise ValueError('Exit arrived before Android event')
        rows.append(dict(tap=i+1, block=measurement['block'], camera=trial['before'], portrait=trial['after'],
                         requested_ms=stages['requested_ms'], interval_ms=stages['interval_ms'],
                         to_request_ms=inbound, **stages['input'],
                         subscriber_ms=(arrival-publish)/1000, max_tick_ms=stages['max_tick_ms'],
                         local_ms=measurement['local_ms'], draw_ms=measurement['draw'],
                         commit_ms=measurement['commit'], error_ms=measurement['error_ms'],
                         **camera))
        if include_status:
            # Offset uncertainty applies only across clocks. A negative value
            # means the local JPEG arrived before the handset status.
            status = measurement['status']
            local = measurement['local_ms']
            rows[-1].update(status_ms=status,
                            status_to_local_ms=round(local-status, 4),
                            status_to_draw_ms=measurement['draw']-status,
                            mode_to_publish_ms=(publish-mode)/1000,
                            mode_to_status_ms=round(status-local+(arrival-mode)/1000, 4))
    return rows


def exit_events(data, trials, receipts):
    """Validate each game transition independently of the viewer's clock."""
    points = sorted(data['points'])
    if not points or any(lost or not 1 <= k <= 10 for _, k, _, _, lost in points):
        raise ValueError('Missing or unknown events')
    samples = data.get('pressure', [])
    if (any(a > b or min(mem, io) < 0 for a, b, mem, io in samples)
            or any(a[1] >= b[0] or a[2] > b[2] or a[3] > b[3]
                   for a, b in zip(samples, samples[1:]))):
        raise ValueError('Invalid pressure counters')
    ticks = [t for t, k, _, _, _ in points if k == TICK]
    for i, (trial, arrival) in enumerate(zip(trials, receipts, strict=True)):
        if trial['action'] != 'exit':
            continue
        old, new = trial['before'], trial['after']
        window = [p for p in points if p[2] in (old, new)]

        def pick(kind, routes, unique=True):
            matches = [p for p in window if p[1] == kind and p[2] in routes]
            if not matches or (unique and len(matches) != 1):
                raise ValueError(f'Tap {i + 1}, event {kind} count {len(matches)}')
            return matches[0]

        opened, _, _, active, _ = pick(MODE, [old])
        request = pick(REQUEST, [old])[0]
        check, _, _, hold, _ = pick(VALIDATED, [old])
        press, _, _, accepted, _ = pick(PRESS, [old])
        release, _, _, released, _ = pick(RELEASE, [old, new])
        mode, _, _, camera, _ = pick(MODE, [new])
        watch, _, _, interval, _ = pick(WATCH, [new], False)
        pixels = pick(PIXELS, [new], False)[0]
        encode = pick(COMPRESS, [new], False)[0]
        publish = pick(PUBLISH, [new], False)[0]
        if (accepted, released, active, camera) != (1, 1, 1, 0) or not press <= release <= arrival or min(hold, interval) < 1:
            raise ValueError('Invalid Back or portrait transition')
        if not (opened <= receipts[i - 1] <= request <= check <= press <= mode
                <= watch <= pixels <= encode <= publish <= arrival):
            raise ValueError('Unexpected control order')
        # Count only complete tick intervals inside this camera activation.
        inside = ticks[bisect_left(ticks, opened):bisect_right(ticks, mode)]
        if len(inside) < 2:
            raise ValueError('Missing camera ticks')
        pauses = [b-a for a, b in zip(inside, inside[1:]) if b-a > 100000]
        # Include both bounding ticks. A gap can start before the request
        # or end after publication, so it is not an additive latency term.
        span = ticks[max(0, bisect_right(ticks, request)-1):bisect_left(ticks, publish)+1]
        gaps = [b-a for a, b in zip(span, span[1:])]
        if not gaps or ticks[0] > request or ticks[-1] < publish:
            raise ValueError('Missing game ticks')
        stages = dict(requested_ms=hold, interval_ms=interval,
                      input=dict(validate_ms=(check-request)/1000, dispatch_ms=(press-check)/1000,
                                 held_ms=(release-press)/1000, mode_ms=(mode-press)/1000,
                                 watch_ms=(watch-mode)/1000, pixels_ms=(pixels-watch)/1000,
                                 mailbox_ms=(encode-pixels)/1000, jpeg_ms=(publish-encode)/1000),
                      max_tick_ms=max(gaps)/1000)
        camera = dict(camera_ms=(mode-opened)/1000, pauses=len(pauses),
                      pause_ms=sum(pauses)/1000, **stalls(samples, opened, mode))
        yield i, request, mode, publish, stages, camera


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('archive', type=Path)
    parser.add_argument('table', type=Path)
    parser.add_argument('--capture', type=Path)
    parser.add_argument('--blocks', type=int, default=2)
    parser.add_argument('--include-status', action='store_true',
                        help='show signed differences from Android status and game mode change')
    args = parser.parse_args()
    if args.capture:
        data = capture(args.capture, args.blocks)
        rows = analyze(data, include_status=args.include_status)
        with args.archive.open('xb') as stream:
            stream.write(gzip.compress(json.dumps(data, separators=(',', ':')).encode(), mtime=0))
    else:
        with gzip.open(args.archive) as stream:
            rows = analyze(json.load(stream), include_status=args.include_status)
    write(args.table, rows)
