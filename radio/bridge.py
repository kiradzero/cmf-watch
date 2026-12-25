"""Lets a host without a Bluetooth stack reach the emulated watch: bridge.py CONTROLLER_PORT LISTEN_PORT.

Run pair.py first. Runs in the cmf-watch-sdk environment and serves one client at a time over TCP. A message is a byte, a big-endian
2-byte length and data. From the client: 0 or 1 writes to the command or shell port, 16 + port turns its notifications
on. To the client: the port and what it notified.
"""
import asyncio
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from radio import bonding  # noqa: E402
from wp2apps import link  # noqa: E402

NOTIFY = (link.CMD_N, link.SHELL_N, link.DATA_N)
WRITE = (link.CMD_W, link.SHELL_W)


async def serve(gatt, reader, writer):
    def pass_on(port):
        return lambda data: writer.write(struct.pack(">BH", port, len(data)) + data)

    try:
        while True:
            kind, size = struct.unpack(">BH", await reader.readexactly(3))
            data = await reader.readexactly(size)
            if kind >= 16:
                await gatt.subscribe(NOTIFY[kind - 16], pass_on(kind - 16))
            else:
                await gatt.write(WRITE[kind], data, response=kind == 1)
    except asyncio.IncompleteReadError:
        pass
    finally:
        writer.close()


async def main(controller, port):
    async with bonding.approved(controller) as gatt:
        async with await asyncio.start_server(lambda r, w: serve(gatt, r, w), "127.0.0.1", port) as server:
            print("Ready", flush=True)
            await server.serve_forever()


if __name__ == "__main__":
    asyncio.run(main(*map(int, sys.argv[1:])))
