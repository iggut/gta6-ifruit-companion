#!/usr/bin/env python3
"""Low-latency relay connecting the paired Android APK to the running GTA VI port.

Features:
- Automatic upstream selection: prefers PengVIn's Unix domain socket, falls back to Vodka HTTP.
- Latest-frame-wins MJPEG pump on GET /stream: drains upstream continuously and drops stale
  intermediate frames so large high-detail Gallery photos never build TCP backlog latency.
- Server-side multi-level stow on POST /api/lock when connected to Vodka: checks phone_visible
  before every Back press so locking from inside Gallery/Pictures backs out completely and
  never sends an extra B press that would make the character crouch.
"""

import argparse
import asyncio
import json
import os
import socket
from pathlib import Path
from urllib.parse import parse_qsl, urlencode, urlsplit


UNAVAILABLE = (
    b"HTTP/1.1 503 Service Unavailable\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)

MAX_HEADER_BYTES = 16 * 1024
MAX_PART_BYTES = 4 * 1024 * 1024
STOW_MAX_PRESSES = 8
STOW_POLL_DELAY_S = 0.22
STOW_TAIL_DELAY_S = 0.20


def tune_tcp_socket(sock):
    """Disable Nagle / delayed-ACK stalls on TCP sockets for crisp touch & MJPEG latency."""
    if sock is None:
        return
    try:
        if sock.family in (socket.AF_INET, socket.AF_INET6):
            sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
    except OSError:
        pass


def quickack(sock):
    """Best-effort Linux TCP_QUICKACK after reads to prevent delayed ACK pauses."""
    if sock is None:
        return
    opt = getattr(socket, "TCP_QUICKACK", None)
    if opt is None:
        return
    try:
        if sock.family in (socket.AF_INET, socket.AF_INET6):
            sock.setsockopt(socket.IPPROTO_TCP, opt, 1)
    except OSError:
        pass


async def copy(source, destination, src_sock=None):
    while data := await source.read(65536):
        if src_sock is not None:
            quickack(src_sock)
        destination.write(data)
        await destination.drain()
    if destination.can_write_eof():
        try:
            destination.write_eof()
        except OSError:
            pass


async def read_http_head(reader, sock=None):
    """Read HTTP start-line + headers ending with CRLFCRLF. Returns (raw_bytes, start_line, headers) or None on EOF."""
    buf = bytearray()
    while b"\r\n\r\n" not in buf:
        line = await reader.readline()
        if not line:
            return None
        if sock is not None:
            quickack(sock)
        buf.extend(line)
        if len(buf) > MAX_HEADER_BYTES:
            raise ValueError("HTTP headers too large")
    raw = bytes(buf)
    lines = raw.decode("latin-1").split("\r\n")
    start_line = lines[0]
    headers = {}
    for hdr in lines[1:]:
        if not hdr or ":" not in hdr:
            continue
        k, v = hdr.split(":", 1)
        headers[k.strip().lower()] = v.strip()
    return raw, start_line, headers


def parse_request_target(start_line):
    parts = start_line.split(" ", 2)
    if len(parts) < 2:
        return "", "", ""
    method = parts[0].upper()
    parsed = urlsplit(parts[1])
    return method, parsed.path, parsed.query


async def read_http_body(reader, headers, sock=None):
    """Read a bounded HTTP message body using Content-Length or Transfer-Encoding: chunked."""
    te = headers.get("transfer-encoding", "").lower()
    if "chunked" in te:
        out = bytearray()
        while True:
            size_line = await reader.readline()
            if not size_line:
                break
            if sock is not None:
                quickack(sock)
            size_str = size_line.split(b";", 1)[0].strip()
            size = int(size_str, 16)
            out.extend(size_line)
            if size == 0:
                while True:
                    trailer = await reader.readline()
                    out.extend(trailer)
                    if not trailer or trailer in (b"\r\n", b"\n"):
                        break
                break
            chunk = await reader.readexactly(size + 2)
            out.extend(chunk)
        return bytes(out)
    cl_raw = headers.get("content-length")
    if cl_raw is not None:
        cl = max(0, int(cl_raw))
        if cl == 0:
            return b""
        data = await reader.readexactly(cl)
        if sock is not None:
            quickack(sock)
        return data
    return b""


async def read_mjpeg_part(source, src_sock=None):
    """Read one multipart JPEG part and return a normalized --frame part with Content-Length."""
    content_length = 0
    saw_header = False
    while True:
        line = await source.readline()
        if not line:
            return None
        if src_sock is not None:
            quickack(src_sock)
        stripped = line.strip()
        if not stripped:
            if saw_header:
                break
            continue
        if stripped.startswith(b"--"):
            saw_header = False
            content_length = 0
            continue
        saw_header = True
        if b":" in stripped:
            k, v = stripped.split(b":", 1)
            if k.strip().lower() == b"content-length":
                try:
                    content_length = int(v.strip())
                except ValueError:
                    content_length = 0

    if content_length > 0:
        if content_length > MAX_PART_BYTES:
            raise ValueError(f"MJPEG frame too large: {content_length}")
        jpeg = await source.readexactly(content_length)
        if src_sock is not None:
            quickack(src_sock)
    else:
        # Fallback SOI/EOI scan if upstream omits Content-Length.
        buf = bytearray()
        prev = -1
        started = False
        while True:
            chunk = await source.read(16384)
            if not chunk:
                return None
            if src_sock is not None:
                quickack(src_sock)
            for b in chunk:
                if not started:
                    if prev == 0xFF and b == 0xD8:
                        started = True
                        buf.extend((0xFF, 0xD8))
                else:
                    buf.append(b)
                    if prev == 0xFF and b == 0xD9:
                        jpeg = bytes(buf)
                        break
                    if len(buf) > MAX_PART_BYTES:
                        started = False
                        buf.clear()
                prev = b
            else:
                continue
            break

    header = (
        f"--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {len(jpeg)}\r\n\r\n"
    ).encode("ascii")
    return header + jpeg + b"\r\n"


async def proxy_mjpeg_latest(source, upstream, reader, writer, client_sock, upstream_sock, initial_req):
    """Forward /stream with a single-slot latest-frame-wins buffer to eliminate TCP backlog."""
    upstream.write(initial_req)
    await upstream.drain()

    resp = await read_http_head(source, upstream_sock)
    if resp is None:
        return
    raw_resp, status_line, _ = resp
    writer.write(raw_resp)
    await writer.drain()

    if " 200 " not in (status_line + " "):
        await copy(source, writer, upstream_sock)
        return

    slot = {"part": None}
    new_frame = asyncio.Event()
    stopped = asyncio.Event()

    async def pump_upstream():
        try:
            while not stopped.is_set():
                part = await read_mjpeg_part(source, upstream_sock)
                if part is None:
                    break
                slot["part"] = part
                new_frame.set()
        finally:
            stopped.set()
            new_frame.set()

    async def pump_client():
        try:
            while True:
                await new_frame.wait()
                new_frame.clear()
                part = slot["part"]
                if part is not None:
                    slot["part"] = None
                    writer.write(part)
                    await writer.drain()
                if stopped.is_set():
                    break
        finally:
            stopped.set()

    async def watch_client_close():
        try:
            while await reader.read(4096):
                if client_sock is not None:
                    quickack(client_sock)
        finally:
            stopped.set()
            new_frame.set()

    tasks = [
        asyncio.create_task(pump_upstream()),
        asyncio.create_task(pump_client()),
        asyncio.create_task(watch_client_close()),
    ]
    await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
    for task in tasks:
        if not task.done():
            task.cancel()
    await asyncio.gather(*tasks, return_exceptions=True)


async def vodka_http_request(port, method, path_and_query, timeout=2.5):
    """Send a single short HTTP/1.1 request to Vodka's local companion API."""
    reader, writer = await asyncio.wait_for(
        asyncio.open_connection("127.0.0.1", port), timeout=timeout
    )
    sock = writer.get_extra_info("socket")
    tune_tcp_socket(sock)
    try:
        req = (
            f"{method} {path_and_query} HTTP/1.1\r\n"
            f"Host: 127.0.0.1:{port}\r\n"
            "Connection: close\r\n"
            "Content-Length: 0\r\n\r\n"
        ).encode("ascii")
        writer.write(req)
        await writer.drain()
        resp = await asyncio.wait_for(read_http_head(reader, sock), timeout=timeout)
        if resp is None:
            return 0, b""
        _, status_line, headers = resp
        parts = status_line.split(" ", 2)
        code = int(parts[1]) if len(parts) >= 2 and parts[1].isdigit() else 0
        if "content-length" in headers or "chunked" in headers.get("transfer-encoding", "").lower():
            body = await asyncio.wait_for(read_http_body(reader, headers, sock), timeout=timeout)
        else:
            body = await asyncio.wait_for(reader.read(65536), timeout=timeout)
        return code, body
    finally:
        writer.close()
        try:
            await writer.wait_closed()
        except OSError:
            pass


def build_auth_query(raw_query):
    params = []
    for k, v in parse_qsl(raw_query, keep_blank_values=True):
        if k in ("t", "pin"):
            params.append((k, v))
    return urlencode(params)


async def _drain_stream(port, auth_qs):
    """Keep Vodka's asi_clients >= 1 while stowing so on_present() updates phone_visible live."""
    reader, writer = await asyncio.open_connection("127.0.0.1", port)
    sock = writer.get_extra_info("socket")
    tune_tcp_socket(sock)
    try:
        req = (
            f"GET /stream?{auth_qs} HTTP/1.1\r\n"
            f"Host: 127.0.0.1:{port}\r\n"
            "Connection: close\r\n\r\n"
        ).encode("ascii")
        writer.write(req)
        await writer.drain()
        while await reader.read(65536):
            if sock is not None:
                quickack(sock)
    except asyncio.CancelledError:
        raise
    except OSError:
        pass
    finally:
        writer.close()
        try:
            await writer.wait_closed()
        except OSError:
            pass


async def vodka_stow_all(port, raw_query):
    """Safely back out of nested Vodka phone apps without pressing B once stowed.

    Holds an internal /stream connection open during stow so vodka-fruitbowl.exe keeps
    running on_present() (asi_clients >= 1). Because Vodka's ifruit-companion.asi can
    leave phone_visible stuck True after the portrait RT disappears, we also verify
    that the published frame counter is still advancing before every B press — stopping
    immediately once frames stop advancing (zero extra B press -> zero crouch).
    """
    auth_qs = build_auth_query(raw_query)
    if not auth_qs:
        return
    status_path = f"/api/status?{auth_qs}"
    back_path = f"/api/input?{auth_qs}&btn=B&ms=60"
    keep_stream = asyncio.create_task(_drain_stream(port, auth_qs))
    try:
        code, body = await vodka_http_request(port, "GET", status_path)
        if code != 200:
            return
        data = json.loads(body.decode("utf-8", errors="replace"))
        if not data.get("phone_visible", False):
            return
        f0 = int(data.get("frames", 0))
        await asyncio.sleep(0.20)
        code, body = await vodka_http_request(port, "GET", status_path)
        if code != 200:
            return
        data = json.loads(body.decode("utf-8", errors="replace"))
        if not data.get("phone_visible", False):
            return
        f1 = int(data.get("frames", 0))
        if f1 == f0:
            return

        for _ in range(STOW_MAX_PRESSES):
            code, _ = await vodka_http_request(port, "POST", back_path)
            if code != 200:
                return
            await asyncio.sleep(STOW_POLL_DELAY_S)
            code, body = await vodka_http_request(port, "GET", status_path)
            if code != 200:
                return
            data = json.loads(body.decode("utf-8", errors="replace"))
            if not data.get("phone_visible", False):
                return
            fa = int(data.get("frames", 0))
            await asyncio.sleep(STOW_TAIL_DELAY_S)
            code, body = await vodka_http_request(port, "GET", status_path)
            if code != 200:
                return
            data = json.loads(body.decode("utf-8", errors="replace"))
            if not data.get("phone_visible", False):
                return
            fb = int(data.get("frames", 0))
            if fb == fa:
                return
    except asyncio.CancelledError:
        raise
    except Exception:
        return
    finally:
        keep_stream.cancel()
        try:
            await keep_stream
        except (asyncio.CancelledError, Exception):
            pass


def json_keepalive_response(payload, close=False):
    body = json.dumps(payload, separators=(",", ":")).encode("utf-8")
    conn = "close" if close else "keep-alive"
    return (
        b"HTTP/1.1 200 OK\r\n"
        b"Content-Type: application/json\r\n"
        + f"Content-Length: {len(body)}\r\nConnection: {conn}\r\n\r\n".encode("ascii")
        + body
    )


async def handle_vodka_keepalive(reader, writer, client_sock, first_req, vodka_port, stow_state):
    """Handle keep-alive HTTP requests toward Vodka, intercepting /api/lock for safe multi-level stow."""
    pending = first_req
    upstream = None
    source = None
    upstream_sock = None

    async def close_upstream():
        nonlocal source, upstream, upstream_sock
        if upstream is not None:
            upstream.close()
            try:
                await upstream.wait_closed()
            except OSError:
                pass
        source = None
        upstream = None
        upstream_sock = None

    async def ensure_upstream():
        nonlocal source, upstream, upstream_sock
        if upstream is None or upstream.is_closing():
            source, upstream = await asyncio.open_connection("127.0.0.1", vodka_port)
            upstream_sock = upstream.get_extra_info("socket")
            tune_tcp_socket(upstream_sock)

    def cancel_stow():
        task = stow_state.get("task")
        if task is not None and not task.done():
            task.cancel()
        stow_state["task"] = None

    try:
        while True:
            req = pending if pending is not None else await read_http_head(reader, client_sock)
            pending = None
            if req is None:
                break
            raw_req, start_line, req_headers = req
            req_body = await read_http_body(reader, req_headers, client_sock)
            client_wants_close = req_headers.get("connection", "").lower() == "close"
            method, path, query = parse_request_target(start_line)

            if path == "/api/lock" and method in ("POST", "GET"):
                cancel_stow()
                stow_state["task"] = asyncio.create_task(vodka_stow_all(vodka_port, query))
                writer.write(
                    json_keepalive_response({"ok": True, "stowing": True}, close=client_wants_close)
                )
                await writer.drain()
                if client_wants_close:
                    break
                continue

            if path in ("/api/unlock", "/api/input", "/api/input/seq"):
                cancel_stow()

            # Forward this HTTP request to Vodka (retry once if a reused upstream closed cleanly).
            resp = None
            for attempt in range(2):
                reused = upstream is not None and not upstream.is_closing()
                await ensure_upstream()
                try:
                    upstream.write(raw_req)
                    if req_body:
                        upstream.write(req_body)
                    await upstream.drain()
                    resp = await read_http_head(source, upstream_sock)
                    if resp is not None:
                        break
                except OSError:
                    pass
                await close_upstream()
                if not reused or attempt == 1:
                    raise ConnectionError("Vodka upstream closed")

            raw_resp, _, resp_headers = resp
            has_len = "content-length" in resp_headers
            is_chunked = "chunked" in resp_headers.get("transfer-encoding", "").lower()
            upstream_closes = resp_headers.get("connection", "").lower() == "close"

            if has_len or is_chunked:
                resp_body = await read_http_body(source, resp_headers, upstream_sock)
                writer.write(raw_resp)
                if resp_body:
                    writer.write(resp_body)
                await writer.drain()
                if upstream_closes:
                    await close_upstream()
                if client_wants_close:
                    break
            else:
                # Response length delimited by EOF: stream it through and close both sides cleanly.
                writer.write(raw_resp)
                await writer.drain()
                await copy(source, writer, upstream_sock)
                await close_upstream()
                break
    finally:
        await close_upstream()


async def serve(args):
    title_socket = (
        Path(args.socket)
        if args.socket
        else Path(os.environ["XDG_RUNTIME_DIR"]) / "ifruit-companion/pengvin.sock"
    )
    connections = 0
    max_connections = 32
    stow_state = {"task": None}

    async def client(reader, writer):
        nonlocal connections
        if connections >= max_connections:
            writer.close()
            try:
                await writer.wait_closed()
            except OSError:
                pass
            return
        connections += 1
        upstream = None
        client_sock = writer.get_extra_info("socket")
        tune_tcp_socket(client_sock)
        try:
            first_req = await read_http_head(reader, client_sock)
            if first_req is None:
                return
            raw_req, start_line, _ = first_req
            method, path, _ = parse_request_target(start_line)

            try:
                source, upstream = await asyncio.open_unix_connection(title_socket)
                upstream_sock = None
                is_vodka = False
            except (FileNotFoundError, ConnectionRefusedError):
                is_vodka = True
                source = None
                upstream_sock = None

            if not is_vodka:
                if method == "GET" and path == "/stream":
                    await proxy_mjpeg_latest(
                        source, upstream, reader, writer, client_sock, upstream_sock, raw_req
                    )
                else:
                    upstream.write(raw_req)
                    await upstream.drain()
                    tasks = [
                        asyncio.create_task(copy(reader, upstream, client_sock)),
                        asyncio.create_task(copy(source, writer, upstream_sock)),
                    ]
                    done, pending = await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
                    if any(t.exception() is not None for t in done):
                        for task in pending:
                            task.cancel()
                    elif pending:
                        await asyncio.wait(pending, timeout=5.0)
                        for task in pending:
                            if not task.done():
                                task.cancel()
                    await asyncio.gather(*tasks, return_exceptions=True)
            else:
                if method == "GET" and path == "/stream":
                    source, upstream = await asyncio.open_connection("127.0.0.1", args.vodka_port)
                    upstream_sock = upstream.get_extra_info("socket")
                    tune_tcp_socket(upstream_sock)
                    await proxy_mjpeg_latest(
                        source, upstream, reader, writer, client_sock, upstream_sock, raw_req
                    )
                else:
                    await handle_vodka_keepalive(
                        reader, writer, client_sock, first_req, args.vodka_port, stow_state
                    )
        except (OSError, ValueError, asyncio.IncompleteReadError, ConnectionError):
            if upstream is None:
                try:
                    writer.write(UNAVAILABLE)
                    await writer.drain()
                except OSError:
                    pass
        finally:
            if upstream is not None:
                upstream.close()
                try:
                    await upstream.wait_closed()
                except OSError:
                    pass
            writer.close()
            try:
                await writer.wait_closed()
            except OSError:
                pass
            connections -= 1

    async with await asyncio.start_server(
        client,
        args.address,
        args.port,
        backlog=64,
        reuse_address=True,
    ) as server:
        await server.serve_forever()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--address", required=True)
    parser.add_argument("--port", type=int, default=8768)
    parser.add_argument("--vodka-port", type=int, default=8769)
    parser.add_argument(
        "--socket",
        help="Path to PengVIn's Unix socket (default: $XDG_RUNTIME_DIR/ifruit-companion/pengvin.sock)",
    )
    asyncio.run(serve(parser.parse_args()))
