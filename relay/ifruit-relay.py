#!/usr/bin/env python3
"""Low-latency relay connecting the paired Android APK to the running GTA VI port.

Features:
- Automatic upstream selection: prefers PengVIn's Unix domain socket, falls back to Vodka HTTP.
- Latest-frame-wins MJPEG pump on GET /stream: drains upstream continuously and drops stale
  intermediate frames so large high-detail Gallery photos never build TCP backlog latency.
- Normalizes chunked upstream /stream responses to unchunked Connection: close HTTP/1.1 so both
  standard HTTP clients (curl, browsers) and the Android APK parse frames cleanly.
- Bounded request headers/bodies, read/write/idle timeouts, and framed HTTP/1.1 keep-alive on
  both PengVIn and Vodka connections to prevent memory exhaustion and connection lockouts.
- Server-side multi-level stow on POST /api/lock when connected to Vodka: checks phone_visible
  and live frame progression before every Back press so locking from inside Gallery/Pictures
  backs out completely and never sends an extra B press that would make the character crouch.
"""

import argparse
import asyncio
import json
import os
import socket
from pathlib import Path
from urllib.parse import parse_qsl, urlencode


UNAVAILABLE = (
    b"HTTP/1.1 503 Service Unavailable\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)
BAD_REQUEST = (
    b"HTTP/1.1 400 Bad Request\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)
UNAUTHORIZED = (
    b"HTTP/1.1 401 Unauthorized\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)
REQUEST_TIMEOUT = (
    b"HTTP/1.1 408 Request Timeout\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)
PAYLOAD_TOO_LARGE = (
    b"HTTP/1.1 413 Payload Too Large\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)
HEADERS_TOO_LARGE = (
    b"HTTP/1.1 431 Request Header Fields Too Large\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)

MAX_HEADER_BYTES = 16 * 1024
MAX_REQUEST_BODY_BYTES = 64 * 1024
MAX_RESPONSE_BODY_BYTES = 4 * 1024 * 1024
MAX_PART_BYTES = 4 * 1024 * 1024
MAX_CHUNK_LINE_BYTES = 256
MAX_CONNECTIONS = 32
STREAM_READER_LIMIT = 64 * 1024

HEADER_READ_TIMEOUT_S = 5.0
KEEPALIVE_IDLE_TIMEOUT_S = 15.0
BODY_READ_TIMEOUT_S = 10.0
UPSTREAM_IO_TIMEOUT_S = 10.0
STREAM_WRITE_TIMEOUT_S = 15.0

STOW_MAX_PRESSES = 8
STOW_POLL_DELAY_S = 0.22
STOW_TAIL_DELAY_S = 0.20

_HEX_BYTES = frozenset(b"0123456789abcdefABCDEF")

# Vodka sees relay traffic as localhost, including requests from the network.
# Only expose the companion API, never local pairing/administration routes.
COMPANION_ROUTES = {
    "GET": {"/api/status", "/stream"},
    "POST": {"/api/unlock", "/api/lock", "/api/input", "/api/input/seq", "/api/resync", "/api/touch", "/api/look", "/api/camera"},
}


class HttpClientError(Exception):
    response = BAD_REQUEST


class BadRequestError(HttpClientError):
    response = BAD_REQUEST


class UnauthorizedError(HttpClientError):
    response = UNAUTHORIZED


class RequestTimeoutError(HttpClientError):
    response = REQUEST_TIMEOUT


class PayloadTooLargeError(HttpClientError):
    response = PAYLOAD_TOO_LARGE


class HeadersTooLargeError(HttpClientError):
    response = HEADERS_TOO_LARGE


class IdleTimeoutError(Exception):
    """Raised when a keep-alive client sends no further request before the idle timeout."""


def tune_tcp_socket(sock):
    """Disable Nagle / delayed-ACK stalls and enable TCP keepalive probes on TCP sockets."""
    if sock is None:
        return
    try:
        if sock.family in (socket.AF_INET, socket.AF_INET6):
            sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_KEEPALIVE, 1)
            for name, value in (
                ("TCP_KEEPIDLE", 15),
                ("TCP_KEEPINTVL", 5),
                ("TCP_KEEPCNT", 3),
            ):
                opt = getattr(socket, name, None)
                if opt is not None:
                    sock.setsockopt(socket.IPPROTO_TCP, opt, value)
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


def tune_stream_output(writer, sock):
    """Keep unsent frames in the replaceable slot instead of the TCP queue."""
    writer.transport.set_write_buffer_limits(high=8192, low=0)
    if sock is None:
        return
    try:
        # Limit unsent bytes while keeping TCP's full window for in-flight data.
        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NOTSENT_LOWAT, 8192)
    except (AttributeError, OSError):
        try:
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 65536)
        except OSError:
            pass


def _is_ascii_digits(text):
    return bool(text) and text.isascii() and text.isdigit()


def _parse_chunk_size(line):
    size_str = line.split(b";", 1)[0].strip()
    if not size_str or not all(b in _HEX_BYTES for b in size_str):
        return None
    return int(size_str, 16)


def _remaining_timeout(deadline):
    remaining = deadline - asyncio.get_running_loop().time()
    if remaining <= 0:
        raise asyncio.TimeoutError()
    return remaining


async def _await_with_timeout(coro, timeout):
    if timeout is None:
        return await coro
    return await asyncio.wait_for(coro, timeout=timeout)


async def _drain_with_timeout(writer, timeout):
    await _await_with_timeout(writer.drain(), timeout)


async def close_writer(writer, timeout=2.0):
    """Close a stream writer; bound wait_closed and abort a transport that never finishes."""
    if writer is None:
        return
    transport = getattr(writer, "transport", None)
    try:
        writer.close()
    except OSError:
        pass
    try:
        await asyncio.wait_for(writer.wait_closed(), timeout=timeout)
    except (OSError, asyncio.TimeoutError):
        if transport is not None:
            transport.abort()
    except asyncio.CancelledError:
        if transport is not None:
            transport.abort()
        raise


async def copy(source, destination, src_sock=None, *, read_timeout=None, write_timeout=None):
    while True:
        data = await _await_with_timeout(source.read(65536), read_timeout)
        if not data:
            break
        if src_sock is not None:
            quickack(src_sock)
        destination.write(data)
        await _drain_with_timeout(destination, write_timeout)
    if destination.can_write_eof():
        try:
            destination.write_eof()
        except OSError:
            pass


async def read_http_head(
    reader,
    sock=None,
    *,
    first_line_timeout=HEADER_READ_TIMEOUT_S,
    header_timeout=HEADER_READ_TIMEOUT_S,
    is_client=True,
    idle_ok=False,
):
    """Read HTTP start-line + headers ending with CRLFCRLF within bounded size and timeouts.

    Returns (raw_bytes, start_line, headers) or None on clean EOF before the start line.
    """
    try:
        first_line = await asyncio.wait_for(reader.readline(), timeout=first_line_timeout)
    except asyncio.TimeoutError as exc:
        if idle_ok:
            raise IdleTimeoutError() from exc
        if is_client:
            raise RequestTimeoutError("client header timeout") from exc
        raise TimeoutError("upstream header timeout") from exc
    except (ValueError, asyncio.LimitOverrunError) as exc:
        if is_client:
            raise HeadersTooLargeError("HTTP header line too large") from exc
        raise ValueError("HTTP header line too large") from exc

    if not first_line:
        return None
    if sock is not None:
        quickack(sock)
    if first_line in (b"\r\n", b"\n"):
        if is_client:
            raise BadRequestError("empty HTTP start line")
        raise ValueError("empty HTTP start line")
    if len(first_line) > MAX_HEADER_BYTES:
        if is_client:
            raise HeadersTooLargeError("HTTP headers too large")
        raise ValueError("HTTP headers too large")

    buf = bytearray(first_line)
    deadline = asyncio.get_running_loop().time() + header_timeout

    while True:
        try:
            remaining = _remaining_timeout(deadline)
            line = await asyncio.wait_for(reader.readline(), timeout=remaining)
        except asyncio.TimeoutError as exc:
            if is_client:
                raise RequestTimeoutError("client header timeout") from exc
            raise TimeoutError("upstream header timeout") from exc
        except (ValueError, asyncio.LimitOverrunError) as exc:
            if is_client:
                raise HeadersTooLargeError("HTTP header line too large") from exc
            raise ValueError("HTTP header line too large") from exc

        if not line:
            return None
        if sock is not None:
            quickack(sock)
        buf.extend(line)
        if len(buf) > MAX_HEADER_BYTES:
            if is_client:
                raise HeadersTooLargeError("HTTP headers too large")
            raise ValueError("HTTP headers too large")
        if line in (b"\r\n", b"\n"):
            break

    raw = bytes(buf)
    if is_client:
        content = raw.replace(b"\r\n", b"")
        if b"\r" in content or b"\n" in content or b"\0" in content:
            raise BadRequestError("invalid line ending or NUL in request")
    lines = raw.decode("latin-1").split("\r\n")
    start_line = lines[0].rstrip("\r\n")
    if is_client:
        parts = start_line.split(" ", 2)
        if len(parts) < 2 or not parts[0] or not parts[1]:
            raise BadRequestError("malformed HTTP request line")

    headers = {}
    for hdr in lines[1:]:
        if not hdr:
            continue
        if ":" not in hdr:
            if is_client:
                raise BadRequestError("malformed HTTP header")
            continue
        k, v = hdr.split(":", 1)
        if is_client and (not k or any(c.isspace() for c in k)):
            raise BadRequestError("invalid header name")
        key = k.strip().lower()
        val = v.strip()
        if key == "content-length":
            if not _is_ascii_digits(val):
                if is_client:
                    raise BadRequestError("invalid Content-Length")
                raise ValueError("invalid Content-Length")
            if key in headers and headers[key] != val:
                if is_client:
                    raise BadRequestError("conflicting Content-Length headers")
                raise ValueError("conflicting Content-Length headers")
        elif key == "transfer-encoding" and key in headers:
            val = f"{headers[key]}, {val}"
        headers[key] = val

    if is_client and "transfer-encoding" in headers and "content-length" in headers:
        raise BadRequestError("both Transfer-Encoding and Content-Length present")

    return raw, start_line, headers


def parse_request_target(start_line, *, is_vodka=False):
    parts = start_line.split(" ")
    if len(parts) != 3 or parts[2] not in ("HTTP/1.0", "HTTP/1.1"):
        raise BadRequestError("malformed HTTP request line")
    method = parts[0]
    path, _, query = parts[1].partition("?")
    fruitbowl_aim = is_vodka and method == "POST" and path == "/api/aim"
    if path not in COMPANION_ROUTES.get(method, ()) and not fruitbowl_aim:
        raise BadRequestError("unknown companion route")
    return method, path, query


def parse_status_code(status_line):
    parts = status_line.split(" ", 2)
    return int(parts[1]) if len(parts) >= 2 and _is_ascii_digits(parts[1]) else 0


async def read_http_body(
    reader,
    headers,
    sock=None,
    *,
    max_bytes=MAX_REQUEST_BODY_BYTES,
    timeout=BODY_READ_TIMEOUT_S,
    is_client=True,
    dechunk=False,
):
    """Read a bounded HTTP message body using Content-Length or Transfer-Encoding: chunked.

    Limits are enforced BEFORE allocating or reading payload bytes.
    """
    deadline = asyncio.get_running_loop().time() + timeout
    te = headers.get("transfer-encoding", "").strip().lower()
    if te:
        if "chunked" not in te or (is_client and te != "chunked"):
            if is_client:
                raise BadRequestError("unsupported Transfer-Encoding")
            raise ValueError("unsupported Transfer-Encoding")
        out = bytearray()
        total = 0
        while True:
            try:
                remaining = _remaining_timeout(deadline)
                size_line = await asyncio.wait_for(reader.readline(), timeout=remaining)
            except asyncio.TimeoutError as exc:
                if is_client:
                    raise RequestTimeoutError("client body timeout") from exc
                raise TimeoutError("upstream body timeout") from exc
            except (ValueError, asyncio.LimitOverrunError) as exc:
                if is_client:
                    raise BadRequestError("chunk size line too long") from exc
                raise ValueError("chunk size line too long") from exc

            if not size_line:
                if is_client:
                    raise BadRequestError("unexpected EOF in chunked body")
                raise asyncio.IncompleteReadError(bytes(out), None)
            if len(size_line) > MAX_CHUNK_LINE_BYTES:
                if is_client:
                    raise BadRequestError("chunk size line too long")
                raise ValueError("chunk size line too long")
            if sock is not None:
                quickack(sock)
            # Chunk framing, extensions and trailers count toward the same budget.
            total += len(size_line)
            if total > max_bytes:
                if is_client:
                    raise PayloadTooLargeError("HTTP body too large")
                raise ValueError("HTTP body too large")

            size = _parse_chunk_size(size_line)
            if size is None:
                if is_client:
                    raise BadRequestError("invalid chunk size")
                raise ValueError("invalid chunk size")
            if size > max_bytes or (size > 0 and total + size + 2 > max_bytes):
                if is_client:
                    raise PayloadTooLargeError("HTTP body too large")
                raise ValueError("HTTP body too large")

            if not dechunk:
                out.extend(size_line)
            if size == 0:
                trailer_bytes = 0
                while True:
                    try:
                        remaining = _remaining_timeout(deadline)
                        trailer = await asyncio.wait_for(reader.readline(), timeout=remaining)
                    except asyncio.TimeoutError as exc:
                        if is_client:
                            raise RequestTimeoutError("client trailer timeout") from exc
                        raise TimeoutError("upstream trailer timeout") from exc
                    if not trailer:
                        if is_client:
                            raise BadRequestError("unexpected EOF in chunk trailer")
                        raise asyncio.IncompleteReadError(bytes(out), None)
                    total += len(trailer)
                    if total > max_bytes:
                        if is_client:
                            raise PayloadTooLargeError("HTTP body too large")
                        raise ValueError("HTTP body too large")
                    trailer_bytes += len(trailer)
                    if trailer_bytes > MAX_HEADER_BYTES:
                        if is_client:
                            raise HeadersTooLargeError("chunk trailers too large")
                        raise ValueError("chunk trailers too large")
                    if not dechunk:
                        out.extend(trailer)
                    if trailer in (b"\r\n", b"\n"):
                        break
                break

            try:
                remaining = _remaining_timeout(deadline)
                chunk = await asyncio.wait_for(reader.readexactly(size + 2), timeout=remaining)
            except asyncio.TimeoutError as exc:
                if is_client:
                    raise RequestTimeoutError("client body timeout") from exc
                raise TimeoutError("upstream body timeout") from exc
            if sock is not None:
                quickack(sock)
            if not chunk.endswith(b"\r\n"):
                if is_client:
                    raise BadRequestError("missing CRLF after chunk")
                raise ValueError("missing CRLF after chunk")
            total += size + 2
            out.extend(chunk[:-2] if dechunk else chunk)
        return bytes(out)

    cl_raw = headers.get("content-length")
    if cl_raw is not None:
        cl_str = cl_raw.strip()
        if not _is_ascii_digits(cl_str):
            if is_client:
                raise BadRequestError("invalid Content-Length")
            raise ValueError("invalid Content-Length")
        cl = int(cl_str)
        if cl > max_bytes:
            if is_client:
                raise PayloadTooLargeError("HTTP body too large")
            raise ValueError("HTTP body too large")
        if cl == 0:
            return b""
        try:
            remaining = _remaining_timeout(deadline)
            data = await asyncio.wait_for(reader.readexactly(cl), timeout=remaining)
        except asyncio.TimeoutError as exc:
            if is_client:
                raise RequestTimeoutError("client body timeout") from exc
            raise TimeoutError("upstream body timeout") from exc
        if sock is not None:
            quickack(sock)
        return data

    return b""


class ChunkedStreamReader:
    """Incrementally decodes an HTTP/1.1 Transfer-Encoding: chunked response stream."""

    def __init__(self, source, src_sock=None):
        self._source = source
        self._src_sock = src_sock
        self._buf = bytearray()
        self._chunk_remaining = 0
        self._eof = False

    async def _fill(self, timeout=None):
        if self._eof:
            return False
        if self._chunk_remaining == 0:
            size_line = await _await_with_timeout(self._source.readline(), timeout)
            if not size_line:
                self._eof = True
                return False
            if len(size_line) > MAX_CHUNK_LINE_BYTES:
                raise ValueError("chunk size line too long")
            if self._src_sock is not None:
                quickack(self._src_sock)
            size = _parse_chunk_size(size_line)
            if size is None:
                raise ValueError("invalid chunk size in upstream stream")
            if size == 0:
                trailer_bytes = 0
                while True:
                    trailer = await _await_with_timeout(
                        self._source.readline(),
                        UPSTREAM_IO_TIMEOUT_S if timeout is None else timeout,
                    )
                    if not trailer:
                        break
                    trailer_bytes += len(trailer)
                    if trailer_bytes > MAX_HEADER_BYTES:
                        raise ValueError("chunk trailers too large")
                    if trailer in (b"\r\n", b"\n"):
                        break
                self._eof = True
                return False
            self._chunk_remaining = size

        to_read = min(self._chunk_remaining, 65536)
        data = await _await_with_timeout(self._source.read(to_read), timeout)
        if not data:
            self._eof = True
            return False
        if self._src_sock is not None:
            quickack(self._src_sock)
        self._buf.extend(data)
        self._chunk_remaining -= len(data)
        if self._chunk_remaining == 0:
            crlf = await _await_with_timeout(
                self._source.readexactly(2),
                UPSTREAM_IO_TIMEOUT_S if timeout is None else timeout,
            )
            if crlf != b"\r\n":
                raise ValueError("missing CRLF after upstream chunk")
            if self._src_sock is not None:
                quickack(self._src_sock)
        return True

    async def readline(self, max_len=MAX_HEADER_BYTES, timeout=None):
        while True:
            nl = self._buf.find(b"\n")
            if nl != -1:
                if nl + 1 > max_len:
                    raise ValueError("MJPEG header line too long")
                line = bytes(self._buf[: nl + 1])
                del self._buf[: nl + 1]
                return line
            if len(self._buf) > max_len:
                raise ValueError("MJPEG header line too long")
            if not await self._fill(timeout=timeout):
                if self._buf:
                    line = bytes(self._buf)
                    self._buf.clear()
                    return line
                return b""

    async def readuntil(self, marker):
        offset = 0
        while True:
            i = self._buf.find(marker, offset)
            if i >= 0:
                return await self.readexactly(i + len(marker))
            if len(self._buf) > MAX_PART_BYTES:
                raise ValueError("MJPEG frame too large")
            offset = max(0, len(self._buf) - len(marker) + 1)
            if not await self._fill():
                raise asyncio.IncompleteReadError(bytes(self._buf), None)

    async def readexactly(self, n, timeout=None):
        while len(self._buf) < n:
            if not await self._fill(timeout=timeout):
                partial = bytes(self._buf)
                self._buf.clear()
                raise asyncio.IncompleteReadError(partial, n)
        data = bytes(self._buf[:n])
        del self._buf[:n]
        return data


def format_mjpeg_response_head(raw_resp):
    """Strip Transfer-Encoding / Content-Length / Connection and enforce Connection: close."""
    lines = raw_resp.decode("latin-1").split("\r\n")
    status_line = lines[0]
    out_headers = []
    saw_content_type = False
    for hdr in lines[1:]:
        if not hdr or ":" not in hdr:
            continue
        k, v = hdr.split(":", 1)
        name = k.strip().lower()
        if name in ("transfer-encoding", "content-length", "connection"):
            continue
        if name == "content-type":
            saw_content_type = True
            out_headers.append("Content-Type: multipart/x-mixed-replace; boundary=frame")
            continue
        out_headers.append(f"{k.strip()}: {v.strip()}")
    if not saw_content_type:
        out_headers.append("Content-Type: multipart/x-mixed-replace; boundary=frame")
    out_headers.append("Connection: close")
    return (status_line + "\r\n" + "\r\n".join(out_headers) + "\r\n\r\n").encode("latin-1")


async def _src_readline(source, src_sock, timeout):
    if isinstance(source, ChunkedStreamReader):
        return await source.readline(timeout=timeout)
    line = await _await_with_timeout(source.readline(), timeout)
    if line and src_sock is not None:
        quickack(src_sock)
    return line


async def read_unframed_jpeg(source):
    # readuntil leaves the next part in the stream, including when both
    # frames arrive in one TCP read. StreamReader's line limit can be smaller
    # than a single Gallery photo, so consume scanned prefixes as we go.
    if await source.readexactly(2) != b"\xff\xd8":
        raise ValueError("expected JPEG start")
    jpeg = bytearray(b"\xff\xd8")
    while len(jpeg) <= MAX_PART_BYTES:
        try:
            jpeg.extend(await source.readuntil(b"\xff\xd9"))
        except asyncio.LimitOverrunError as exc:
            jpeg.extend(await source.readexactly(exc.consumed))
            continue
        if len(jpeg) <= MAX_PART_BYTES:
            return bytes(jpeg)
    raise ValueError("MJPEG frame too large")


async def _src_readexactly(source, src_sock, n, timeout):
    if isinstance(source, ChunkedStreamReader):
        return await source.readexactly(n, timeout=timeout)
    data = await _await_with_timeout(source.readexactly(n), timeout)
    if src_sock is not None:
        quickack(src_sock)
    return data


async def read_mjpeg_part(source, src_sock=None):
    """Read one multipart JPEG part and return a normalized --frame part with Content-Length.

    Waits without timeout for the first non-empty line of the next part (so idle /stream
    connections stay open while the in-game phone is stowed), then applies UPSTREAM_IO_TIMEOUT_S
    once part headers or payload bytes begin arriving.
    """
    content_length = 0
    saw_header = False
    started_part = False
    header_bytes = 0
    while True:
        timeout = UPSTREAM_IO_TIMEOUT_S if started_part else None
        line = await _src_readline(source, src_sock, timeout)
        if not line:
            return None
        stripped = line.strip()
        if not stripped:
            if saw_header:
                break
            continue
        started_part = True
        header_bytes += len(line)
        if header_bytes > MAX_HEADER_BYTES:
            raise ValueError("MJPEG part headers too large")
        if stripped.startswith(b"--"):
            saw_header = False
            content_length = 0
            continue
        saw_header = True
        if b":" in stripped:
            k, v = stripped.split(b":", 1)
            if k.strip().lower() == b"content-length":
                val = v.strip()
                if val.isdigit():
                    content_length = int(val)
                else:
                    content_length = 0

    if content_length > 0:
        if content_length > MAX_PART_BYTES:
            raise ValueError(f"MJPEG frame too large: {content_length}")
        jpeg = await _src_readexactly(source, src_sock, content_length, UPSTREAM_IO_TIMEOUT_S)
    else:
        jpeg = await asyncio.wait_for(read_unframed_jpeg(source), UPSTREAM_IO_TIMEOUT_S)

    header = (
        f"--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {len(jpeg)}\r\n\r\n"
    ).encode("ascii")
    return header + jpeg + b"\r\n"


async def proxy_mjpeg_latest(
    source,
    upstream,
    reader,
    writer,
    client_sock,
    upstream_sock,
    initial_req,
    initial_body=b"",
    on_response_start=None,
):
    """Forward /stream with a single-slot latest-frame-wins buffer to eliminate TCP backlog."""
    upstream.write(initial_req)
    if initial_body:
        upstream.write(initial_body)
    await _drain_with_timeout(upstream, UPSTREAM_IO_TIMEOUT_S)

    resp = await read_http_head(
        source,
        upstream_sock,
        first_line_timeout=UPSTREAM_IO_TIMEOUT_S,
        header_timeout=UPSTREAM_IO_TIMEOUT_S,
        is_client=False,
    )
    if resp is None:
        raise ConnectionError("stream closed before response")
    raw_resp, status_line, resp_headers = resp
    status_code = parse_status_code(status_line)

    if status_code != 200:
        if on_response_start is not None:
            on_response_start()
        writer.write(raw_resp)
        await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
        await copy(
            source,
            writer,
            upstream_sock,
            read_timeout=UPSTREAM_IO_TIMEOUT_S,
            write_timeout=STREAM_WRITE_TIMEOUT_S,
        )
        return

    if on_response_start is not None:
        on_response_start()
    tune_stream_output(writer, client_sock)
    writer.write(format_mjpeg_response_head(raw_resp))
    await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)

    is_chunked = "chunked" in resp_headers.get("transfer-encoding", "").lower()
    part_source = ChunkedStreamReader(source, upstream_sock) if is_chunked else source

    slot = {"part": None}
    new_frame = asyncio.Event()
    stopped = asyncio.Event()

    async def pump_upstream():
        try:
            while not stopped.is_set():
                part = await read_mjpeg_part(part_source, upstream_sock)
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
                    await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                if stopped.is_set() and slot["part"] is None:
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

    receiving = asyncio.create_task(pump_upstream())
    sending = asyncio.create_task(pump_client())
    watching = asyncio.create_task(watch_client_close())
    try:
        # Upstream EOF signals the sender via new_frame. Let it flush the
        # newest complete part even if an earlier write was backpressured.
        await asyncio.wait((sending, watching), return_when=asyncio.FIRST_COMPLETED)
    finally:
        for task in (receiving, sending, watching):
            task.cancel()
        await asyncio.gather(receiving, sending, watching, return_exceptions=True)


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
        await _drain_with_timeout(writer, timeout)
        resp = await read_http_head(
            reader,
            sock,
            first_line_timeout=timeout,
            header_timeout=timeout,
            is_client=False,
        )
        if resp is None:
            return 0, b""
        _, status_line, headers = resp
        code = parse_status_code(status_line)
        if "content-length" in headers or "chunked" in headers.get("transfer-encoding", "").lower():
            body = await read_http_body(
                reader,
                headers,
                sock,
                max_bytes=MAX_RESPONSE_BODY_BYTES,
                timeout=timeout,
                is_client=False,
                dechunk=True,
            )
        else:
            # Connection: close responses may be split across TCP reads.
            try:
                await asyncio.wait_for(reader.readexactly(MAX_RESPONSE_BODY_BYTES + 1), timeout)
            except asyncio.IncompleteReadError as exc:
                body = exc.partial
            else:
                raise ValueError("HTTP body too large")
        return code, body
    finally:
        await close_writer(writer)


def build_auth_query(raw_query):
    params = []
    for k, v in parse_qsl(raw_query, keep_blank_values=True):
        if k in ("t", "pin"):
            params.append((k, v))
    return urlencode(params)


async def _drain_stream(port, auth_qs):
    """Keep Vodka's asi_clients >= 1 while stowing so on_present() updates phone_visible live."""
    reader, writer = await asyncio.wait_for(
        asyncio.open_connection("127.0.0.1", port), timeout=UPSTREAM_IO_TIMEOUT_S
    )
    sock = writer.get_extra_info("socket")
    tune_tcp_socket(sock)
    try:
        req = (
            f"GET /stream?{auth_qs} HTTP/1.1\r\n"
            f"Host: 127.0.0.1:{port}\r\n"
            "Connection: close\r\n\r\n"
        ).encode("ascii")
        writer.write(req)
        await _drain_with_timeout(writer, UPSTREAM_IO_TIMEOUT_S)
        while await asyncio.wait_for(reader.read(65536), timeout=UPSTREAM_IO_TIMEOUT_S):
            if sock is not None:
                quickack(sock)
    except asyncio.CancelledError:
        raise
    except (OSError, asyncio.TimeoutError):
        pass
    finally:
        await close_writer(writer)


async def vodka_status(port, auth_qs):
    """Check pairing and read the backend's current capabilities and phone state."""
    code, body = await vodka_http_request(port, "GET", f"/api/status?{auth_qs}")
    if code in (401, 403):
        raise UnauthorizedError()
    if code != 200:
        raise ConnectionError("Vodka status unavailable")
    status = json.loads(body)
    if not isinstance(status, dict) or not isinstance(status.get("phone_visible"), bool):
        raise ValueError("invalid Vodka status")
    return status


def visible_frame(status):
    if not status["phone_visible"]:
        return None
    frame = status.get("frames")
    if not isinstance(frame, int) or frame < 0:
        raise ValueError("invalid Vodka frame counter")
    return frame


async def vodka_visible_frame(port, auth_qs):
    return visible_frame(await vodka_status(port, auth_qs))


async def vodka_stow_all(port, auth_qs, baseline):
    """Keep capture active during stow. Only press Back after seeing new frames.

    A stale phone_visible or a counter reset after a restart must not trigger
    another Back in the world, where it can make the character crouch.
    """
    back_path = f"/api/input?{auth_qs}&btn=B&ms=60"
    keep_stream = asyncio.create_task(_drain_stream(port, auth_qs))
    try:
        for _ in range(STOW_MAX_PRESSES):
            await asyncio.sleep(STOW_TAIL_DELAY_S)
            current = await vodka_visible_frame(port, auth_qs)
            if current is None or current <= baseline:
                return
            code, _ = await vodka_http_request(port, "POST", back_path)
            if code != 200:
                return
            await asyncio.sleep(STOW_POLL_DELAY_S)
            baseline = await vodka_visible_frame(port, auth_qs)
            if baseline is None or baseline < current:
                return
    except (OSError, asyncio.TimeoutError, ValueError, HttpClientError, asyncio.IncompleteReadError):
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


def _client_wants_close(start_line, headers):
    conn = headers.get("connection", "").lower()
    if "close" in conn:
        return True
    parts = start_line.split(" ", 2)
    version = parts[2] if len(parts) >= 3 else "HTTP/1.1"
    if version.startswith("HTTP/1.0") and "keep-alive" not in conn:
        return True
    return False


async def handle_http_keepalive(
    reader,
    writer,
    client_sock,
    first_req,
    first_body,
    *,
    is_vodka,
    title_socket,
    vodka_port,
    stow_state,
    source=None,
    upstream=None,
    upstream_sock=None,
    on_response_start=None,
    reset_response_state=None,
):
    """Handle framed, timeout-bounded HTTP/1.1 keep-alive requests for PengVIn or Vodka."""
    pending = (first_req, first_body)

    async def close_upstream():
        nonlocal source, upstream, upstream_sock
        if upstream is not None:
            await close_writer(upstream)
        source = None
        upstream = None
        upstream_sock = None

    async def ensure_upstream():
        nonlocal source, upstream, upstream_sock
        if upstream is not None and (upstream.is_closing() or source.at_eof()):
            await close_upstream()
        if upstream is None:
            if is_vodka:
                source, upstream = await asyncio.wait_for(
                    asyncio.open_connection("127.0.0.1", vodka_port),
                    timeout=UPSTREAM_IO_TIMEOUT_S,
                )
                upstream_sock = upstream.get_extra_info("socket")
                tune_tcp_socket(upstream_sock)
            else:
                source, upstream = await asyncio.wait_for(
                    asyncio.open_unix_connection(title_socket),
                    timeout=UPSTREAM_IO_TIMEOUT_S,
                )
                upstream_sock = None

    def cancel_stow():
        task = stow_state.get("task")
        if task is not None and not task.done():
            task.cancel()
        stow_state["task"] = None

    try:
        while True:
            if reset_response_state is not None:
                reset_response_state()
            if pending is not None:
                req, req_body = pending
                pending = None
            else:
                req = await read_http_head(
                    reader,
                    client_sock,
                    first_line_timeout=KEEPALIVE_IDLE_TIMEOUT_S,
                    header_timeout=HEADER_READ_TIMEOUT_S,
                    is_client=True,
                    idle_ok=True,
                )
                if req is None:
                    break
                req_body = await read_http_body(
                    reader,
                    req[2],
                    client_sock,
                    max_bytes=MAX_REQUEST_BODY_BYTES,
                    timeout=BODY_READ_TIMEOUT_S,
                    is_client=True,
                )

            raw_req, start_line, req_headers = req
            client_wants_close = _client_wants_close(start_line, req_headers)
            method, path, query = parse_request_target(start_line, is_vodka=is_vodka)

            if path == "/stream":
                await ensure_upstream()
                await proxy_mjpeg_latest(
                    source, upstream, reader, writer, client_sock, upstream_sock,
                    raw_req, req_body, on_response_start=on_response_start,
                )
                break

            if is_vodka and path == "/api/lock":
                auth_qs = build_auth_query(query)
                if not auth_qs:
                    raise UnauthorizedError()
                # Validate with the live game *before* acknowledging or touching
                # an existing stow. Two rapid lock events share the same task.
                status = await vodka_status(vodka_port, auth_qs)
                if status.get("batch_input") is not True:
                    baseline = visible_frame(status)
                    task = stow_state.get("task")
                    if baseline is not None and (task is None or task.done()):
                        stow_state["task"] = asyncio.create_task(
                            vodka_stow_all(vodka_port, auth_qs, baseline)
                        )
                    if on_response_start is not None:
                        on_response_start()
                    writer.write(json_keepalive_response(
                        {"ok": True, "stowing": True}, close=client_wants_close,
                    ))
                    await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                    if client_wants_close:
                        break
                    continue

            # Only status polling is safe to replay after a lost response.
            # The upstream may already have accepted a tap or a whole sequence.
            resp = None
            for attempt in range(2):
                reused = upstream is not None and not upstream.is_closing()
                await ensure_upstream()
                try:
                    upstream.write(raw_req)
                    if req_body:
                        upstream.write(req_body)
                    await _drain_with_timeout(upstream, UPSTREAM_IO_TIMEOUT_S)
                    resp = await read_http_head(
                        source,
                        upstream_sock,
                        first_line_timeout=UPSTREAM_IO_TIMEOUT_S,
                        header_timeout=UPSTREAM_IO_TIMEOUT_S,
                        is_client=False,
                    )
                    if resp is not None:
                        break
                except (OSError, asyncio.TimeoutError, TimeoutError):
                    pass
                await close_upstream()
                if method != "GET" or not reused or attempt == 1:
                    raise ConnectionError("upstream closed")

            raw_resp, resp_status_line, resp_headers = resp
            status_code = parse_status_code(resp_status_line)
            if is_vodka and 200 <= status_code < 300 and path in (
                "/api/unlock", "/api/input", "/api/input/seq"
            ):
                cancel_stow()
            no_body = (100 <= status_code < 200) or status_code in (204, 304)
            has_len = "content-length" in resp_headers
            is_chunked = "chunked" in resp_headers.get("transfer-encoding", "").lower()
            upstream_closes = "close" in resp_headers.get("connection", "").lower()

            if no_body:
                if on_response_start is not None:
                    on_response_start()
                writer.write(raw_resp)
                await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                if upstream_closes:
                    await close_upstream()
                if client_wants_close or status_code in (401, 403):
                    break
            elif has_len or is_chunked:
                resp_body = await read_http_body(
                    source,
                    resp_headers,
                    upstream_sock,
                    max_bytes=MAX_RESPONSE_BODY_BYTES,
                    timeout=UPSTREAM_IO_TIMEOUT_S,
                    is_client=False,
                )
                if on_response_start is not None:
                    on_response_start()
                writer.write(raw_resp)
                if resp_body:
                    writer.write(resp_body)
                await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                if upstream_closes:
                    await close_upstream()
                # A rejected pairing has no business holding a keep-alive slot.
                if client_wants_close or status_code in (401, 403):
                    break
            else:
                # Response length delimited by EOF: stream it through and close both sides cleanly.
                if on_response_start is not None:
                    on_response_start()
                writer.write(raw_resp)
                await _drain_with_timeout(writer, STREAM_WRITE_TIMEOUT_S)
                await copy(
                    source,
                    writer,
                    upstream_sock,
                    read_timeout=UPSTREAM_IO_TIMEOUT_S,
                    write_timeout=STREAM_WRITE_TIMEOUT_S,
                )
                await close_upstream()
                break
    finally:
        await close_upstream()


async def serve(args):
    title_socket = None
    if hasattr(asyncio, "open_unix_connection"):
        if args.socket:
            title_socket = Path(args.socket)
        elif os.environ.get("XDG_RUNTIME_DIR"):
            title_socket = Path(os.environ["XDG_RUNTIME_DIR"]) / "ifruit-companion/pengvin.sock"
    connections = 0
    stow_state = {"task": None}

    async def client(reader, writer):
        nonlocal connections
        if connections >= MAX_CONNECTIONS:
            await close_writer(writer)
            return
        connections += 1
        upstream = None
        response_started = False
        client_sock = writer.get_extra_info("socket")
        tune_tcp_socket(client_sock)

        def mark_response_started():
            nonlocal response_started
            response_started = True

        def reset_response_started():
            nonlocal response_started
            response_started = False

        try:
            first_req = await read_http_head(
                reader,
                client_sock,
                first_line_timeout=HEADER_READ_TIMEOUT_S,
                header_timeout=HEADER_READ_TIMEOUT_S,
                is_client=True,
            )
            if first_req is None:
                return
            _, _, first_headers = first_req
            first_body = await read_http_body(
                reader,
                first_headers,
                client_sock,
                max_bytes=MAX_REQUEST_BODY_BYTES,
                timeout=BODY_READ_TIMEOUT_S,
                is_client=True,
            )
            source = None
            if title_socket is not None:
                try:
                    source, upstream = await asyncio.wait_for(
                        asyncio.open_unix_connection(title_socket),
                        timeout=UPSTREAM_IO_TIMEOUT_S,
                    )
                except (FileNotFoundError, ConnectionRefusedError):
                    pass

            await handle_http_keepalive(
                reader,
                writer,
                client_sock,
                first_req,
                first_body,
                is_vodka=upstream is None,
                title_socket=title_socket,
                vodka_port=args.vodka_port,
                stow_state=stow_state,
                source=source,
                upstream=upstream,
                on_response_start=mark_response_started,
                reset_response_state=reset_response_started,
            )
            # handle_http_keepalive closes upstream in its finally block.
            upstream = None
        except IdleTimeoutError:
            pass
        except HttpClientError as exc:
            if not response_started:
                try:
                    writer.write(exc.response)
                    await _drain_with_timeout(writer, 2.0)
                except (OSError, asyncio.TimeoutError):
                    pass
        except (
            OSError,
            ValueError,
            TimeoutError,
            asyncio.TimeoutError,
            asyncio.IncompleteReadError,
            ConnectionError,
        ):
            if not response_started:
                try:
                    writer.write(UNAVAILABLE)
                    await _drain_with_timeout(writer, 2.0)
                except (OSError, asyncio.TimeoutError):
                    pass
        finally:
            if upstream is not None:
                await close_writer(upstream)
            await close_writer(writer)
            connections -= 1

    async with await asyncio.start_server(
        client,
        args.address,
        args.port,
        backlog=64,
        limit=STREAM_READER_LIMIT,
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
