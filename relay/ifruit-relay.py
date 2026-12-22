#!/usr/bin/env python3
"""Relay the paired APK's connection to the running port."""

import argparse
import asyncio
import os
from pathlib import Path


UNAVAILABLE = (
    b"HTTP/1.1 503 Service Unavailable\r\n"
    b"Connection: close\r\nContent-Length: 0\r\n\r\n"
)


async def copy(source, destination):
    while data := await source.read(65536):
        destination.write(data)
        await destination.drain()
    if destination.can_write_eof():
        destination.write_eof()


async def serve(args):
    title_socket = (
        Path(args.socket)
        if args.socket
        else Path(os.environ["XDG_RUNTIME_DIR"]) / "ifruit-companion/pengvin.sock"
    )
    connections = 0

    async def client(reader, writer):
        nonlocal connections
        if connections >= 24:
            writer.close()
            return
        connections += 1
        upstream = None
        try:
            try:
                source, upstream = await asyncio.open_unix_connection(title_socket)
            except (FileNotFoundError, ConnectionRefusedError):
                source, upstream = await asyncio.open_connection("127.0.0.1", args.vodka_port)
            tasks = [asyncio.create_task(copy(reader, upstream)), asyncio.create_task(copy(source, writer))]
            try:
                await asyncio.gather(*tasks)
            finally:
                for task in tasks:
                    task.cancel()
                await asyncio.gather(*tasks, return_exceptions=True)
        except OSError:
            if upstream is None:
                writer.write(UNAVAILABLE)
        finally:
            if upstream is not None:
                upstream.close()
            writer.close()
            connections -= 1

    async with await asyncio.start_server(client, args.address, args.port) as server:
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
