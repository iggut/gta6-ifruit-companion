"""Run with python3 -m unittest discover -s relay. No game or handset required."""

import asyncio
import importlib.util
import unittest
from pathlib import Path
from unittest.mock import AsyncMock, Mock, patch


here = Path(__file__).parent
spec = importlib.util.spec_from_file_location("relay", here / "ifruit-relay.py")
relay = importlib.util.module_from_spec(spec)
spec.loader.exec_module(relay)

OK = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}"
STATUS = b"GET /api/status?t=example HTTP/1.1\r\n\r\n"
LOCK = b"POST /api/lock?t=example HTTP/1.1\r\n\r\n"
INPUT = b"POST /api/input?t=example&btn=A HTTP/1.1\r\n\r\n"
PART = b"--camera\r\nContent-Type: image/jpeg\r\n\r\n"
JPEG = b"\xff\xd8test\xff\xd9"


def chunked(part):
    return (b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"
            + b"%x\r\n" % len(part) + part + b"\r\n0\r\n\r\n")


class RelayTests(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        self.stow = {}
        self.calls = []
        self.replies = []
        self.game = await asyncio.start_server(self.backend, "127.0.0.1", 0)
        self.port = self.game.sockets[0].getsockname()[1]
        self.proxy = await asyncio.start_server(self.forward, "127.0.0.1", 0)

    async def asyncTearDown(self):
        for server in (self.proxy, self.game):
            server.close()
            await server.wait_closed()
        task = self.stow.get("task")
        if task is not None:
            task.cancel()
            await asyncio.gather(task, return_exceptions=True)

    async def backend(self, reader, writer):
        try:
            while True:
                req = await reader.readuntil(b"\r\n\r\n")
                self.calls.append(req)
                reply = self.replies.pop(0) if self.replies else None
                if reply is None:
                    break  # lost reply after the game accepted the request
                writer.write(reply)
                await writer.drain()
                if b"Connection: close" in req:
                    break
        except (ConnectionError, asyncio.IncompleteReadError):
            pass
        finally:
            writer.close()
            await writer.wait_closed()

    async def forward(self, reader, writer):
        try:
            head = await relay.read_http_head(reader)
            await relay.handle_http_keepalive(
                reader, writer, None, head, b"", is_vodka=True,
                title_socket=None, vodka_port=self.port, stow_state=self.stow,
            )
        except relay.HttpClientError as exc:
            writer.write(exc.response)
        except ConnectionError:
            writer.write(relay.UNAVAILABLE)
        finally:
            writer.close()
            await writer.wait_closed()

    async def request(self, *requests):
        reader, writer = await asyncio.open_connection("127.0.0.1", self.proxy.sockets[0].getsockname()[1])
        try:
            writer.write(b"".join(requests[:-1]) + requests[-1][:-2] + b"Connection: close\r\n\r\n")
            await writer.drain()
            return await asyncio.wait_for(reader.read(), 2)
        finally:
            writer.close()
            await writer.wait_closed()

    async def test_do_not_replay_a_tap_after_lost_response(self):
        self.replies = [OK, None, OK]
        reply = await self.request(STATUS, INPUT)
        self.assertEqual(len(self.calls), 2)
        self.assertIn(b"503", reply)

    async def test_status_can_retry_after_lost_response(self):
        self.replies = [OK, None, OK]
        self.assertEqual(await self.request(STATUS, STATUS), OK + OK)

    async def test_stream_on_reused_connection_also_gets_normalized(self):
        stream = b"GET /stream?t=example HTTP/1.1\r\n\r\n"
        self.replies = [OK, chunked(PART + JPEG + b"\r\n")]
        reply = await self.request(STATUS, stream)
        self.assertNotIn(b"Transfer-Encoding:", reply)
        self.assertIn(b"boundary=frame", reply)
        self.assertTrue(reply.endswith(JPEG + b"\r\n"))

    async def test_fetch_stream_keeps_frame_bytes_with_binary_media_type(self):
        self.replies = [chunked(PART + JPEG + b"\r\n")]
        reply = await self.request(b"GET /stream HTTP/1.1\r\nAccept: application/octet-stream\r\n\r\n")
        self.assertIn(b"Content-Type: application/octet-stream\r\n", reply)
        self.assertNotIn(b"multipart/", reply)
        self.assertTrue(reply.endswith(JPEG + b"\r\n"))

    async def test_stream_strips_ifv1_negotiation_header(self):
        self.replies = [chunked(PART + JPEG + b"\r\n")]
        req = (
            b"GET /stream HTTP/1.1\r\n"
            b"Authorization: Bearer tok:1234\r\n"
            b"X-iFruit-Video: avc-v1\r\n"
            b"Accept: application/octet-stream\r\n\r\n"
        )
        reply = await self.request(req)
        self.assertIn(b"200 OK", reply)
        self.assertEqual(len(self.calls), 1)
        self.assertNotIn(b"x-ifruit-video", self.calls[0].lower())
        self.assertIn(b"Authorization: Bearer tok:1234\r\n", self.calls[0])

    async def test_stream_passes_through_ifv1_framing_without_mjpeg_parsing(self):
        payload = b"IFV1" + b"\x00" * 20 + b"\x00\x00\x00\x01\x65"
        resp = (
            b"HTTP/1.1 200 OK\r\n"
            b"Content-Type: application/octet-stream\r\n"
            b"X-iFruit-Framing: ifv1\r\n"
            + f"Content-Length: {len(payload)}\r\n\r\n".encode("ascii")
            + payload
        )
        self.replies = [resp]
        reply = await self.request(b"GET /stream HTTP/1.1\r\nAccept: application/octet-stream\r\n\r\n")
        self.assertIn(b"X-iFruit-Framing: ifv1\r\n", reply)
        self.assertTrue(reply.endswith(payload))

    async def test_stow_needs_live_authenticated_status(self):
        self.replies = [b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n"]
        self.assertIn(b"401", await self.request(LOCK))
        self.assertIsNone(self.stow.get("task"))

    async def test_stow_without_game(self):
        self.assertIn(b"503", await self.request(LOCK))
        self.assertIsNone(self.stow.get("task"))

    async def test_standalone_vodka_owns_stow(self):
        self.replies = [
            relay.json_keepalive_response({"phone_visible": True, "batch_input": True}),
            OK,
        ]
        self.assertEqual(await self.request(LOCK), OK)
        self.assertIn(b"GET /api/status?", self.calls[0])
        self.assertIn(b"POST /api/lock?", self.calls[1])
        self.assertIsNone(self.stow.get("task"))

    async def test_stow_can_parse_chunked_status(self):
        status = b'{"phone_visible":true,"frames":44}'
        self.replies = [chunked(status)]
        self.assertEqual(await relay.vodka_http_request(self.port, "GET", "/api/status"), (200, status))

    async def test_only_forward_phone_endpoints(self):
        self.replies = [OK, OK]
        await self.request(STATUS, b"GET /local/settings HTTP/1.1\r\n\r\n")
        self.assertEqual(self.calls, [STATUS])

    async def test_forward_fruitbowl_aim_without_replaying(self):
        aim = b"POST /api/aim?t=example&rx=.5&ry=0 HTTP/1.1\r\n\r\n"
        self.replies = [OK, None, OK]
        reply = await self.request(STATUS, aim)
        self.assertIn(b"503", reply)
        self.assertEqual(len(self.calls), 2)
        self.assertIn(aim.split(b"\r\n")[0], self.calls[1])

    async def test_invalid_input_cannot_interrupt_stow(self):
        self.stow["task"] = asyncio.create_task(asyncio.Event().wait())
        self.replies = [b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n"]
        self.assertIn(b"401", await self.request(INPUT))
        self.assertIsNotNone(self.stow.get("task"))
        self.assertFalse(self.stow["task"].done())

    async def test_no_back_on_stale_visible_or_reset_frame_counter(self):
        for frame in (20, 1):
            with self.subTest(frame=frame):
                self.calls.clear()
                self.replies = [
                    relay.json_keepalive_response({"phone_visible": True, "frames": f})
                    for f in (20, frame)
                ]
                with patch.object(relay, "_drain_stream", new=AsyncMock()):
                    self.assertIn(b'"stowing":true', await self.request(LOCK))
                    await self.stow["task"]
                self.assertEqual(len(self.calls), 2)
                self.assertFalse(any(b"btn=B" in call for call in self.calls))

    async def test_no_extra_back_after_stow(self):
        self.replies = [
            relay.json_keepalive_response({"phone_visible": True, "frames": f})
            for f in (20, 21, 22, 22)
        ]
        self.replies.insert(2, OK)
        with patch.object(relay, "_drain_stream", new=AsyncMock()):
            self.assertIn(b'"stowing":true', await self.request(LOCK))
            await self.stow["task"]
        self.assertEqual(sum(b"btn=B" in call for call in self.calls), 1)

    async def test_lengthless_parts_do_not_eat_next_frame(self):
        for use_chunks in (False, True):
            with self.subTest(chunked=use_chunks):
                src = asyncio.StreamReader()
                frames = (PART + JPEG + b"\r\n") * 2
                src.feed_data(chunked(frames).split(b"\r\n\r\n", 1)[1] if use_chunks else frames)
                src.feed_eof()
                if use_chunks:
                    src = relay.ChunkedStreamReader(src)
                first = await relay.read_mjpeg_part(src)
                self.assertIn(JPEG, first)
                self.assertEqual(await relay.read_mjpeg_part(src), first)

    async def test_slow_reader_gets_last_complete_frame_on_close(self):
        consumed = asyncio.Event()

        class Source(asyncio.StreamReader):
            async def readline(self):
                data = await super().readline()
                if not data:
                    consumed.set()
                return data

        source, reader = Source(), asyncio.StreamReader()
        source.feed_data(b"HTTP/1.1 200 OK\r\n\r\n" + PART + JPEG + b"\r\n")
        sent_first = asyncio.Event()
        resume = asyncio.Event()
        writes = []

        async def drain():
            if len(writes) == 2:
                sent_first.set()
                await resume.wait()

        writer = Mock()
        writer.write = writes.append
        writer.drain = drain
        upstream = Mock(drain=AsyncMock())
        task = asyncio.create_task(relay.proxy_mjpeg_latest(
            source, upstream, reader, writer, None, None, b"GET /stream HTTP/1.1\r\n\r\n",
        ))
        await asyncio.wait_for(sent_first.wait(), 1)
        final_jpeg = JPEG.replace(b"test", b"last")
        source.feed_data(PART + JPEG + b"\r\n" + PART + final_jpeg + b"\r\n")
        source.feed_eof()
        await asyncio.wait_for(consumed.wait(), 1)
        resume.set()
        await asyncio.wait_for(task, 1)
        self.assertEqual(len(writes), 3)  # response head, first frame, latest frame
        self.assertIn(final_jpeg, writes[-1])

    def test_installer_copies_match(self):
        for name in ("ifruit-relay.py", "install-relay.sh"):
            bundled = here.parent / "pengvin" / "ifruit-companion" / "relay" / name
            self.assertEqual((here / name).read_bytes(), bundled.read_bytes())

    async def test_chunk_framing_counts_toward_request_limit(self):
        # 1-byte payload chunks with long extensions: payload is tiny but wire bytes
        # exceed the 64 KiB limit, so it must be rejected before buffering it all.
        ext = b"e" * 60
        body = b"".join(b"1;x=" + ext + b"\r\nA\r\n" for _ in range(1100)) + b"0\r\n\r\n"
        self.assertGreater(len(body), relay.MAX_REQUEST_BODY_BYTES)
        reader = asyncio.StreamReader()
        reader.feed_data(body)
        reader.feed_eof()
        with self.assertRaises(relay.PayloadTooLargeError):
            await relay.read_http_body(
                reader, {"transfer-encoding": "chunked"}, None, is_client=True
            )

    async def test_small_chunked_request_still_reads(self):
        reader = asyncio.StreamReader()
        reader.feed_data(b"4\r\nWiki\r\n0\r\n\r\n")
        reader.feed_eof()
        data = await relay.read_http_body(
            reader, {"transfer-encoding": "chunked"}, None, is_client=True
        )
        self.assertEqual(data, b"4\r\nWiki\r\n0\r\n\r\n")

    async def test_close_writer_aborts_stuck_transport(self):
        aborted = []

        class StuckWriter:
            transport = Mock(abort=lambda: aborted.append(True))

            def close(self):
                pass

            async def wait_closed(self):
                await asyncio.sleep(60)

        start = asyncio.get_running_loop().time()
        await relay.close_writer(StuckWriter(), timeout=0.05)
        self.assertEqual(aborted, [True])
        self.assertLess(asyncio.get_running_loop().time() - start, 1.0)

    async def test_rejected_pairing_closes_keepalive_connection(self):
        self.replies = [
            b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n",
            OK,
        ]
        reply = await self.request(STATUS, STATUS)
        self.assertIn(b"401", reply)
        self.assertEqual(len(self.calls), 1)

    async def test_web_companion_served_with_csp(self):
        reply = await self.request(b"GET / HTTP/1.1\r\n\r\n")
        self.assertIn(b"HTTP/1.1 200 OK", reply)
        self.assertIn(b"Content-Security-Policy:", reply)
        self.assertIn(b"<title>iFruit Companion</title>", reply)
        self.assertEqual(len(self.calls), 0)

    async def test_config_route_forwarded(self):
        cfg = b"POST /api/config?fps=30&quality=82 HTTP/1.1\r\nAuthorization: Bearer tok:1234\r\n\r\n"
        self.replies = [OK]
        reply = await self.request(cfg)
        self.assertEqual(reply, OK)
        self.assertIn(b"POST /api/config?fps=30&quality=82", self.calls[0])

    async def test_vodka_lock_accepts_bearer_header(self):
        self.replies = [
            relay.json_keepalive_response({"phone_visible": True, "batch_input": True}),
            OK,
        ]
        lock = b"POST /api/lock HTTP/1.1\r\nAuthorization: Bearer example:4321\r\n\r\n"
        self.assertEqual(await self.request(lock), OK)
        self.assertIn(b"GET /api/status HTTP/1.1", self.calls[0])
        for request in self.calls:
            self.assertIn(b"Authorization: Bearer example:4321", request)
            self.assertNotIn(b"t=example", request)
        self.assertIn(b"POST /api/lock", self.calls[1])

    async def test_websocket_tunnel_forwards_both_directions(self):
        async def ws_backend(reader, writer):
            req = await reader.readuntil(b"\r\n\r\n")
            self.assertIn(b"GET /api/ws", req)
            writer.write(
                b"HTTP/1.1 101 Switching Protocols\r\n"
                b"Upgrade: websocket\r\nConnection: Upgrade\r\n"
                b"Sec-WebSocket-Accept: ok\r\n\r\n"
            )
            await writer.drain()
            data = await reader.readexactly(5)
            self.assertEqual(data, b"hello")
            writer.write(b"world")
            await writer.drain()
            writer.close()
            await writer.wait_closed()

        ws_srv = await asyncio.start_server(ws_backend, "127.0.0.1", 0)
        ws_port = ws_srv.sockets[0].getsockname()[1]

        async def ws_forward(reader, writer):
            head = await relay.read_http_head(reader)
            await relay.handle_http_keepalive(
                reader, writer, None, head, b"", is_vodka=True,
                title_socket=None, vodka_port=ws_port, stow_state={},
            )
            writer.close()
            await writer.wait_closed()

        ws_proxy = await asyncio.start_server(ws_forward, "127.0.0.1", 0)
        try:
            reader, writer = await asyncio.open_connection(
                "127.0.0.1", ws_proxy.sockets[0].getsockname()[1]
            )
            writer.write(
                b"GET /api/ws HTTP/1.1\r\nHost: 127.0.0.1\r\n"
                b"Upgrade: websocket\r\nConnection: Upgrade\r\n"
                b"Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
            )
            await writer.drain()
            head = await reader.readuntil(b"\r\n\r\n")
            self.assertIn(b"101 Switching Protocols", head)
            writer.write(b"hello")
            await writer.drain()
            reply = await asyncio.wait_for(reader.readexactly(5), 2)
            self.assertEqual(reply, b"world")
            writer.close()
            await writer.wait_closed()
        finally:
            ws_proxy.close()
            await ws_proxy.wait_closed()
            ws_srv.close()
            await ws_srv.wait_closed()

    def test_qr_matrix_valid_for_pairing_url(self):
        mat = relay.qr_matrix("http://100.64.0.10:8768/#t=0123456789abcdef&pin=1234")
        n = len(mat)
        self.assertGreaterEqual(n, 25)
        self.assertTrue(all(len(row) == n for row in mat))
        # Top-left finder corners are dark.
        self.assertTrue(mat[0][0] and mat[0][6] and mat[6][0] and mat[6][6])
        rendered = relay.render_qr_terminal("http://100.64.0.10:8768/#t=0123456789abcdef&pin=1234")
        self.assertIn("▄", rendered)

    def test_format_qr_urls_brackets_ipv6_and_encodes_params(self):
        base, web, android = relay.format_qr_urls("::1", 8768, "a+b", "0001")
        self.assertEqual(base, "http://[::1]:8768")
        self.assertEqual(web, "http://[::1]:8768/#t=a%2Bb&pin=0001")
        self.assertEqual(
            android,
            "ifruit://pair?host=http%3A%2F%2F%5B%3A%3A1%5D%3A8768&t=a%2Bb&pin=0001",
        )

    def test_web_companion_uses_bearer_header_for_fetch(self):
        html = relay.WEB_COMPANION_HTML.decode("utf-8")
        self.assertIn("Authorization", html)
        self.assertIn("Bearer ", html)
        self.assertNotIn("/api/status?t=", html)

    async def test_websocket_retries_once_on_stale_reused_upstream(self):
        conn_num = 0

        async def flaky_backend(reader, writer):
            nonlocal conn_num
            conn_num += 1
            if conn_num == 1:
                await reader.readuntil(b"\r\n\r\n")
                writer.write(OK)
                await writer.drain()
                # Read the next request and drop it silently (simulating idle keep-alive close).
                await reader.readuntil(b"\r\n\r\n")
                writer.close()
                await writer.wait_closed()
                return
            req = await reader.readuntil(b"\r\n\r\n")
            self.assertIn(b"GET /api/ws", req)
            writer.write(
                b"HTTP/1.1 101 Switching Protocols\r\n"
                b"Upgrade: websocket\r\nConnection: Upgrade\r\n"
                b"Sec-WebSocket-Accept: ok\r\n\r\n"
            )
            await writer.drain()
            writer.write(b"pong")
            await writer.drain()
            writer.close()
            await writer.wait_closed()

        backend = await asyncio.start_server(flaky_backend, "127.0.0.1", 0)
        backend_port = backend.sockets[0].getsockname()[1]

        async def proxy_handler(reader, writer):
            head = await relay.read_http_head(reader)
            await relay.handle_http_keepalive(
                reader, writer, None, head, b"", is_vodka=True,
                title_socket=None, vodka_port=backend_port, stow_state={},
            )
            writer.close()
            await writer.wait_closed()

        proxy = await asyncio.start_server(proxy_handler, "127.0.0.1", 0)
        try:
            reader, writer = await asyncio.open_connection(
                "127.0.0.1", proxy.sockets[0].getsockname()[1]
            )
            writer.write(STATUS)
            await writer.drain()
            first = await reader.readexactly(len(OK))
            self.assertEqual(first, OK)
            writer.write(
                b"GET /api/ws HTTP/1.1\r\nHost: 127.0.0.1\r\n"
                b"Upgrade: websocket\r\nConnection: Upgrade\r\n"
                b"Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
            )
            await writer.drain()
            head = await reader.readuntil(b"\r\n\r\n")
            self.assertIn(b"101 Switching Protocols", head)
            self.assertEqual(await asyncio.wait_for(reader.readexactly(4), 2), b"pong")
            self.assertEqual(conn_num, 2)
            writer.close()
            await writer.wait_closed()
        finally:
            proxy.close()
            await proxy.wait_closed()
            backend.close()
            await backend.wait_closed()

    def test_pwa_assets_routes_and_https_qr(self):
        self.assertIn("/api/gallery", relay.COMPANION_ROUTES["GET"])
        self.assertIn("/api/gallery/photo", relay.COMPANION_ROUTES["GET"])
        self.assertIn("/api/unpair", relay.COMPANION_ROUTES["POST"])
        self.assertIn("/api/quick/messages", relay.COMPANION_ROUTES["POST"])
        self.assertIn("worker-src 'self'", relay.WEB_COMPANION_CSP)
        self.assertIn(b"iFruit Companion", relay.local_static_response("/manifest.json"))
        sw = relay.local_static_response("/sw.js")
        self.assertIn(b"Service-Worker-Allowed: /", sw)
        self.assertIn(b"skipWaiting", sw)
        self.assertIn(b"<svg", relay.local_static_response("/icon.svg"))
        base, web_url, android_url = relay.format_qr_urls("192.168.1.9", 8768, "tok", "1234", scheme="https")
        self.assertEqual(base, "https://192.168.1.9:8768")
        self.assertTrue(web_url.startswith("https://192.168.1.9:8768/#"))
        self.assertIn("https%3A%2F%2F192.168.1.9%3A8768", android_url)


if __name__ == "__main__":
    unittest.main()
