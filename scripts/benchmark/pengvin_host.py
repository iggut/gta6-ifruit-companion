"""Time Camera Exit on PengVIn with a local WebSocket client and a separate JPEG reader."""
import argparse
import csv
import gzip
import json
from pathlib import Path

from control_host import correlate
from control_response import write
from pengvin_control import exit_events


def capture(folder, blocks):
    """Keep relative numeric timings and route IDs only, never images or setup data."""
    commands = []
    for block in blocks:
        with (folder / (block + '.jsonl')).open() as stream:
            group = [json.loads(line) for line in stream]
        if not group or len(group) % 2:
            raise ValueError('Expected complete blocks')
        commands.extend(group)
    origin = commands[0]['start']
    requests = [dict(action=row['action'], before=row['before'], after=row['after'],
                     timed=row['timed'], start=row['start'] - origin, status=row['status'] - origin,
                     jpeg=row['jpeg'] - origin) for row in commands]
    # A game session can also contain warmup and handset tests. Bound the
    # trace to the commands, allowing for a late reader and bounding ticks.
    limit = max(requests[-1]['jpeg'], requests[-1]['status']) + 1_000_000
    frames = []
    with (folder / 'pg/frames.csv').open() as stream:
        for row in csv.DictReader(stream):
            route = int(row['route'])
            at = int(row['arrival_us']) - origin
            if -1_000_000 <= at <= limit and (not frames or route != frames[-1][0]):
                frames.append([route, at, int(row['timed']), int(row['published_us'])])
    with (folder / 'points.csv').open() as stream:
        points = [[int(t) - origin, int(k), int(route), int(d), int(lost)]
                  for t, k, route, d, lost in csv.reader(stream)]
    with (folder / 'pressure.csv').open() as stream:
        pressure = [[int(row['start']) - origin, int(row['end']) - origin,
                     int(row['mem']), int(row['io'])] for row in csv.DictReader(stream)]
    if any(event[-1] for event in points):
        raise ValueError('Probe reported lost events')
    return dict(commands=requests, frames=frames,
                points=[p for p in points if -1_000_000 <= p[0] <= limit],
                pressure=[p for p in pressure if -1_000_000 <= p[0] <= limit])


def analyze(data):
    commands = data['commands']
    # Require an independent complete JPEG on the same route for each command.
    frames = [dict(route=route, arrival_us=t, timed=marker, published_us=publication)
              for route, t, marker, publication in data['frames']]
    if any(a['arrival_us'] > b['arrival_us'] for a, b in zip(frames, frames[1:])):
        raise ValueError('Reordered desktop stream')
    timing = correlate(commands, frames)
    receipts = [row['observer_us'] + cmd['start'] for cmd, row in zip(commands, timing, strict=True)]
    rows = []
    for i, request, mode, publish, stages, camera in exit_events(data, commands, receipts):
        cmd = commands[i]
        start, status, frame = cmd['start'], cmd['status'], cmd['jpeg']
        if start > request or mode > status or publish > frame:
            raise ValueError('Inconsistent local host timestamps')
        # Signed differences matter. A reader may see the JPEG before the
        # WebSocket delivers the matching status update.
        rows.append(dict(exit=i//2+1, camera=cmd['before'], portrait=cmd['after'],
                         status_ms=(status-start)/1000, frame_ms=(frame-start)/1000,
                         observer_ms=(receipts[i]-start)/1000,
                         status_to_frame_ms=(frame-status)/1000,
                         status_to_observer_ms=(receipts[i]-status)/1000,
                         mode_to_status_ms=(status-mode)/1000,
                         mode_to_publish_ms=(publish-mode)/1000,
                         publish_to_frame_ms=(frame-publish)/1000,
                         publish_to_observer_ms=(receipts[i]-publish)/1000,
                         to_request_ms=(request-start)/1000, requested_ms=stages['requested_ms'],
                         interval_ms=stages['interval_ms'], **stages['input'],
                         max_tick_ms=stages['max_tick_ms'], **camera))
    return rows


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('archive', type=Path)
    parser.add_argument('table', type=Path)
    parser.add_argument('--capture', type=Path)
    parser.add_argument('--blocks', nargs='+', default=['a', 'b'])
    args = parser.parse_args()
    if args.capture:
        data = capture(args.capture, args.blocks)
        rows = analyze(data)
        with args.archive.open('xb') as stream:
            stream.write(gzip.compress(json.dumps(data, separators=(',', ':')).encode(), mtime=0))
    else:
        with gzip.open(args.archive) as source:
            rows = analyze(json.load(source))
    write(args.table, rows)
