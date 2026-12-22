#!/usr/bin/env python3
"""Low-latency relay connecting the paired Android APK to the running GTA VI port."""

import argparse
import asyncio
import os
import socket
from pathlib import Path


UNAVAILABLE = (
    b"HTTP/1.1 503 Service Unavailable\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)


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


async def serve(args):
    title_socket = (
        Path(args.socket)
        if args.socket
        else Path(os.environ["XDG_RUNTIME_DIR"]) / "ifruit-companion/pengvin.sock"
    )
    connections = 0
    max_connections = 32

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
            try:
                source, upstream = await asyncio.open_unix_connection(title_socket)
                upstream_sock = None
            except (FileNotFoundError, ConnectionRefusedError):
                source, upstream = await asyncio.open_connection("127.0.0.1", args.vodka_port)
                upstream_sock = upstream.get_extra_info("socket")
                tune_tcp_socket(upstream_sock)
            tasks = [
                asyncio.create_task(copy(reader, upstream, client_sock)),
                asyncio.create_task(copy(source, writer, upstream_sock)),
            ]
            done, pending = await asyncio.wait(tasks, return_when=asyncio.FIRST_COMPLETED)
            # If one side finishes normally (e.g. half-close), let the other finish briefly;
            # cancel immediately if a task errored out.
            if any(t.exception() is not None for t in done):
                for task in pending:
                    task.cancel()
            elif pending:
                await asyncio.wait(pending, timeout=5.0)
                for task in pending:
                    if not task.done():
                        task.cancel()
            await asyncio.gather(*tasks, return_exceptions=True)
        except OSError:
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
