"""Measure Linux sender receive-window limits during Camera Pro takes."""
import argparse
import gzip
from ipaddress import IPv4Address
import json
from pathlib import Path
import re
import socket
import subprocess
import time

PHONES = ('Fold7', 'REDMAGIC')
TIMERS = ('busy', 'rwnd_limited', 'sndbuf_limited')


def parse(output, peers):
    lines = output.splitlines()
    if len(lines) % 2:
        raise ValueError('Incomplete ss observation')
    for header, info in zip(lines[::2], lines[1::2]):
        _, queue, _, remote, *_ = header.split()
        peer = remote.rsplit(':', 1)[0]
        cookie = re.search(r'\bsk:([a-f0-9]+)\b', header)
        if peer not in peers or not cookie:
            raise ValueError('Unexpected sender socket')
        # iproute2 elides zero counters. Check support with a stalled reader.
        values = dict(re.findall(r'\b(\w+):([^\s(]+)', info))
        timers = []
        for key in TIMERS:
            value = values.get(key, '0ms')
            if not re.fullmatch(r'\d+ms', value):
                raise ValueError('Expected millisecond TCP timers')
            timers.append(int(value[:-2]))
        yield peers.index(peer), cookie[1], [
            int(queue), *(int(values.get(key, 0)) for key in
                          ('bytes_acked', 'notsent', 'bytes_retrans', 'snd_wnd')), *timers]


def snapshot(local, port, peers):
    targets = ' or '.join(f'dst {IPv4Address(peer)}' for peer in peers)
    expr = f'sport = :{int(port)} and src {IPv4Address(local)} and ( {targets} )'
    output = subprocess.check_output(['ss', '-Hntie', 'state', 'established', expr],
                                     text=True, timeout=2)
    return list(parse(output, peers))


def control():
    """Confirm that this kernel and ss expose a growing window timer."""
    host = '127.0.0.1'
    with socket.socket() as listener, socket.socket() as reader:
        listener.bind((host, 0))
        listener.listen()
        reader.settimeout(2)
        reader.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
        reader.connect(listener.getsockname())
        sender, _ = listener.accept()
        with sender:
            def read():
                (_, _, counters), = snapshot(*listener.getsockname(), [host])
                return counters

            sender.settimeout(2)
            for _ in range(20):
                sender.sendall(bytes(1024))
                if len(reader.recv(1024, socket.MSG_WAITALL)) != 1024:
                    raise ValueError('Incomplete control read')
                time.sleep(.01)
            drained = read()
            sender.setblocking(False)
            if sender.send(bytes(262144)) <= reader.getsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF):
                raise ValueError('Could not fill control window')
            time.sleep(.12)
            first = read()
            time.sleep(.20)
            last = read()
            if (drained[1] < 20480 or drained[-2] >= 50 or not drained[4]
                    or first[1] != last[1] or not last[2] or last[4]
                    or last[-2] - first[-2] < 150):
                raise ValueError('Window timer control failed')
            return dict(drained_ms=drained[-2], blocked_ms=last[-2] - first[-2])


def capture(local, port, peers, dest, names=PHONES):
    if (not peers or len(set(peers)) != len(peers) or len(names) != len(peers)
            or len(set(names)) != len(names) or not 0 < port <= 65535):
        raise ValueError('Expected distinct phones and a valid relay port')
    checks = control()
    streams = {}
    start = time.monotonic_ns()
    ready, done = (Path(str(dest) + suffix) for suffix in ('.ready', '.done'))
    if dest.exists() or ready.exists() or done.exists():
        raise FileExistsError('Use a fresh capture path')
    for index in range(10000):
        before = (time.monotonic_ns() - start) // 1000
        if before > 120_000_000:
            raise TimeoutError('Missing end marker')
        final = done.exists()
        batch = snapshot(local, port, peers)
        end = (time.monotonic_ns() - start) // 1000
        for phone, cookie, counters in batch:
            streams.setdefault((phone, cookie), []).append([index, before, end, *counters])
        if final:
            break
        if not index:
            ready.touch(exist_ok=False)
        time.sleep(.018)
    else:
        raise TimeoutError('Too many samples')
    # Never save addresses, ports, kernel identifiers or wall clocks.
    result = dict(control=checks, last=index, streams={
        name: [rows for (i, _), rows in streams.items() if i == phone]
        for phone, name in enumerate(names)})
    with gzip.open(dest, 'xt') as out:
        json.dump(result, out, separators=(',', ':'))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('local')
    parser.add_argument('port', type=int)
    parser.add_argument('phones', nargs='+', metavar='IP', help='Fold7 then REDMAGIC by default')
    parser.add_argument('--single', choices=PHONES, help='Expect one phone address')
    parser.add_argument('dest', type=Path)
    args = parser.parse_args()
    capture(args.local, args.port, args.phones, args.dest, [args.single] if args.single else PHONES)
