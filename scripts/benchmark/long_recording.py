"""Verify long Camera Pro originals and inspect movement beyond the PC limit."""
import argparse
import csv
import gzip
import json
from pathlib import Path

from clips import MOTION_THRESHOLD, decoded, video_deltas

MINUTE = 60_000_000


def capture(path):
    stats, pictures = decoded(path)
    return dict(duration_us=round(stats['seconds'] * 1_000_000),
                pts_us=[t for t, _ in pictures],
                differences=list(video_deltas(path, len(pictures))))


def desktop(stream, start, end, route):
    """Keep only relative arrival times and JPEG sizes for the motion replay."""
    if route <= 0 or abs(end - start - 3 * MINUTE) > 1_000_000:
        raise ValueError('Expected one three-minute camera replay')
    result = []
    for frame in csv.DictReader(stream):
        when = int(frame['arrival_us'])
        if start <= when < end:
            if int(frame['route']) != route or int(frame['published_us']) <= 0:
                raise ValueError('Desktop camera changed or is missing timestamps')
            result.append([when - start, int(frame['bytes'])])
    return dict(span=end - start, pictures=result)


def host_metrics(trace, minute):
    if trace is None:
        return dict(local_frames=None, local_mbps=None, local_pauses=None, local_max_ms=None)
    span, frames = trace['span'], trace['pictures']
    if (abs(span - 3 * MINUTE) > 1_000_000 or not frames
            or any(not 0 <= t < span or size <= 0 for t, size in frames)
            or any(a[0] >= b[0] for a, b in zip(frames, frames[1:]))
            or frames[0][0] > 250_000 or frames[-1][0] < span - 250_000):
        raise ValueError('Incomplete or disordered desktop capture')
    start = minute * MINUTE
    end = (minute + 1) * MINUTE if minute < 2 else span
    sizes = [size for t, size in frames if start <= t < end]
    gaps = [b - a for (a, _), (b, _) in zip(frames, frames[1:]) if start <= b < end]
    if not gaps:
        raise ValueError('No desktop return in this interval')
    return dict(local_frames=len(sizes), local_mbps=round(8 * sum(sizes) / (end - start), 3),
                local_pauses=sum(g > 250_000 for g in gaps), local_max_ms=max(gaps) / 1000)


def analyze(data):
    rows = []
    for label, take in data.items():
        pts = take['pts_us']
        delta = take['differences']
        duration = take['duration_us']
        if (not pts or type(duration) is not int or any(type(t) is not int for t in pts)
                or pts[0] != 0 or not 3 * MINUTE <= pts[-1] <= duration
                or any(b <= a for a, b in zip(pts, pts[1:]))):
            raise ValueError('Expected three minutes of ordered presentation timestamps')
        if (len(delta) != len(pts) - 1
                or any(type(x) is not int or not 0 <= x <= 1024 * 255 for x in delta)):
            raise ValueError('Invalid thumbnail differences')
        for minute in range(3):
            start = minute * MINUTE
            end = (minute + 1) * MINUTE if minute < 2 else duration + 1
            # Attribute a gap to the picture ending it. Only count motion
            # wholly within the interval so a boundary jump cannot pass.
            gaps = [b - a for a, b in zip(pts, pts[1:]) if start <= b < end]
            changes = sum(d > MOTION_THRESHOLD for a, b, d in zip(pts, pts[1:], delta)
                          if start <= a and b < end)
            if not gaps or not changes:
                raise ValueError(f'{label}: no confirmed movement in interval {minute + 1}')
            rows.append(dict(take=label, start_s=start // 1_000_000,
                             end_s=min(duration, end) / 1_000_000,
                             frames=len(gaps) + (minute == 0), changed_pairs=changes,
                             pauses=sum(g > 250_000 for g in gaps), max_ms=max(gaps) / 1000,
                             **host_metrics(take.get('desktop'), minute)))
    if not rows:
        raise ValueError('Empty recording set')
    return rows


def write(path, rows):
    with path.open('w', newline='') as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0], lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('archive', type=Path)
    parser.add_argument('table', type=Path)
    parser.add_argument('--video', nargs=2, action='append', metavar=('LABEL', 'MP4'))
    parser.add_argument('--desktop', nargs=5, action='append', default=[],
                        metavar=('LABEL', 'CSV', 'START_US', 'END_US', 'ROUTE'))
    args = parser.parse_args()
    if args.desktop and not args.video:
        parser.error('Attach desktop captures when creating a new archive')
    if args.video:
        if len(dict(args.video)) != len(args.video):
            parser.error('Use a unique label for each take')
        data = {label: capture(Path(path)) for label, path in args.video}
        for label, path, start, end, route in args.desktop:
            if label not in data or 'desktop' in data[label]:
                parser.error('Expected one video for each distinct desktop label')
            with Path(path).open() as stream:
                data[label]['desktop'] = desktop(stream, int(start), int(end), int(route))
        rows = analyze(data)
        with args.archive.open('xb') as out:
            out.write(gzip.compress(json.dumps(data, separators=(',', ':')).encode(), mtime=0))
    else:
        with gzip.open(args.archive) as stream:
            rows = analyze(json.load(stream))
    write(args.table, rows)
