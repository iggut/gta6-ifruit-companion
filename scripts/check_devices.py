#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Test two new Android pairings on a running local relay. Replaces the pending Android QR."""

import argparse
import base64
import hashlib
import json
import os
import ssl
import time
from contextlib import closing, contextmanager, ExitStack
from http.client import HTTPConnection, HTTPSConnection
from urllib.parse import parse_qs, urlsplit


def desktop_post(port, path, ticket=None, body=b''):
    headers = {'Origin': f'http://127.0.0.1:{port}', 'X-iFruit-Setup': '1'}
    if ticket:
        headers['X-iFruit-Ticket'] = ticket
    with closing(HTTPConnection('127.0.0.1', port, timeout=5)) as conn:
        conn.request('POST', path, body=body, headers=headers)
        response = conn.getresponse()
        if response.status != 200:
            raise RuntimeError(f'Desktop {path.split("?")[0]} returned HTTP {response.status}')
        data = response.read()
        if path == '/secure-qr':
            return response.getheader('X-iFruit-Ticket')
        if path == '/android-link':
            return urlsplit(data.decode())
        return json.loads(data)


@contextmanager
def pinned(host, cert):
    # Pin the relay certificate supplied by the loopback desktop, before any HTTP exchange.
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE
    with closing(HTTPSConnection(host.hostname, host.port, context=ctx, timeout=5)) as conn:
        conn.connect()
        if hashlib.sha256(conn.sock.getpeercert(binary_form=True)).hexdigest() != cert:
            raise RuntimeError('Relay certificate differs from the code')
        yield conn


def android_request(host, cert, auth, pairing=False):
    with pinned(host, cert) as conn:
        headers = {'Authorization': auth}
        if pairing:
            headers['X-iFruit-Device'] = 'Companion test'
            conn.request('POST', '/pair', b'', headers)
        else:
            conn.request('GET', '/api/status', headers=headers)
        response = conn.getresponse()
        if pairing:
            if response.status != 200:
                raise RuntimeError(f'Pairing failed with HTTP {response.status}')
            return json.load(response)
        response.read()
        return response.status


def next_frame(stream):
    prefix = stream.read(2)
    if len(prefix) < 2:
        raise EOFError
    size = prefix[1] & 127
    if size >= 126:
        size = int.from_bytes(stream.read(2 if size == 126 else 8), 'big')
    if size > 1 << 20 or prefix[1] & 128:
        raise RuntimeError('Unexpected WebSocket frame')
    data = stream.read(size)
    if len(data) != size:
        raise EOFError
    return prefix[0], data


@contextmanager
def status_socket(host, cert, auth):
    with pinned(host, cert) as conn:
        key = base64.b64encode(os.urandom(16)).decode()
        headers = {'Authorization': auth, 'Connection': 'Upgrade', 'Upgrade': 'websocket',
                   'Sec-WebSocket-Key': key, 'Sec-WebSocket-Version': '13'}
        conn.request('GET', '/api/ws', headers=headers)
        sock = conn.sock
        with conn.getresponse() as response:
            expected = base64.b64encode(hashlib.sha1(
                (key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').encode()).digest()).decode()
            if response.status != 101 or response.getheader('Sec-WebSocket-Accept') != expected:
                raise RuntimeError('Game socket did not open')
            opcode, data = next_frame(response.fp)
            if opcode != 0x81 or json.loads(data).get('t') != 'status':
                raise RuntimeError('No game status on socket')
            yield sock, response.fp


def verify_sockets(first, second):
    # Discard status events queued before revocation. A timeout is not proof of closure.
    deadline = time.monotonic() + 3
    try:
        while time.monotonic() < deadline:
            next_frame(first[1])
        raise RuntimeError('Revoked socket kept delivering frames')
    except (EOFError, ConnectionResetError, ssl.SSLEOFError):
        pass
    nonce, mask = os.urandom(8), os.urandom(4)
    second[0].sendall(b"\x89\x88" + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(nonce)))
    deadline = time.monotonic() + 3
    while time.monotonic() < deadline:
        if next_frame(second[1]) == (0x8a, nonce):
            print('Revoked socket closed and the other live socket answered a new ping')
            return
    raise RuntimeError('No matching reply on the remaining game socket')


def pair(port):
    ticket = desktop_post(port, '/secure-qr')
    link = desktop_post(port, '/android-link', ticket)
    params = parse_qs(link.query, strict_parsing=True)
    host = urlsplit(params['host'][0])
    if (link.scheme, link.netloc) != ('ifruit', 'pair') or host.scheme != 'https':
        raise RuntimeError('Expected a secure Android code')
    cert = params['cert'][0]
    reply = android_request(host, cert, 'Pair ' + params['code'][0], pairing=True)
    return reply['deviceID'], (host, cert, 'Bearer ' + reply['token'] + ':' + reply['pin'])


def verify_status(devices):
    first, second = devices
    if android_request(*first) != 403 or android_request(*second) != 200:
        raise RuntimeError('Expected rejection only for the removed pairing')


def revoke(port, device_id):
    response = desktop_post(port, '/devices/revoke?id=' + device_id)
    if response.get('ok') is not True or response.get('revoked') is not True:
        raise RuntimeError('The relay did not confirm removal')


def check_devices(port, keep_peer=False, sockets=False):
    """Use only freshly issued credentials. Optionally return both probes for a fixture restart."""
    owned = set()
    try:
        first_id, first = pair(port)
        owned.add(first_id)
        second_id, second = pair(port)
        owned.add(second_id)
        if len(owned) != 2 or first[2] == second[2]:
            raise RuntimeError('The pairings were not distinct')
        if android_request(*first) != 200 or android_request(*second) != 200:
            raise RuntimeError('A new pairing could not read game status')
        result = desktop_post(port, '/devices/rename?id=' + first_id, body=b'Test phone one')
        if result.get('ok') is not True or result.get('renamed') is not True:
            raise RuntimeError('Rename not confirmed')
        records = desktop_post(port, '/devices')['devices']
        names = {d['id']: d['name'] for d in records if d['kind'] == 'android'}
        if names.get(first_id) != 'Test phone one' or names.get(second_id) != 'Companion test':
            raise RuntimeError('Device names are not independent')
        with ExitStack() as stack:
            if sockets:
                a = stack.enter_context(status_socket(*first))
                b = stack.enter_context(status_socket(*second))
                active = {d['id'] for d in desktop_post(port, '/devices')['devices'] if d['active']}
                if not owned <= active:
                    raise RuntimeError('Missing active device')
            revoke(port, first_id)
            owned.remove(first_id)
            if sockets:
                verify_sockets(a, b)
        verify_status((first, second))
        remaining = {d['id'] for d in desktop_post(port, '/devices')['devices']}
        if first_id in remaining or second_id not in remaining:
            raise RuntimeError('Unexpected pairing list after removal')
        print('Two pairings, rename, selective removal and peer access passed')
        if keep_peer:
            owned.remove(second_id)
            return second_id, (first, second)
    finally:
        for device_id in owned:
            revoke(port, device_id)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--desktop-port', type=int, default=18767)
    parser.add_argument('--sockets', action='store_true', help='also open and verify active TLS WebSockets')
    args = parser.parse_args()
    check_devices(args.desktop_port, sockets=args.sockets)
    print('Disposable pairings removed')
