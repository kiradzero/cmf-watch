"""Installs packages on the watch over Bluetooth, the loader first: deploy.py (--watch | --address ADDRESS | --hci-port PORT) [PACKAGE...]

Without packages lists what is installed. Uses the stub's own channel key, so the pairing with Nothing X stays as it is.
Close the Apps menu on the watch first. Runs in the cmf-watch-sdk environment:
bin/sdk-env uv run --locked python ../../flash/deploy.py ...
"""
import argparse
import asyncio
import os
import time
from pathlib import Path

from bleak.exc import BleakError
from wp2apps import blegatt, h4, install, link, package

class Twice:
    """Repeats every notification, as BlueZ does with this watch, to rehearse that in the emulator (DOUBLE=1)."""

    def __init__(self, gatt):
        self.gatt, self.write = gatt, gatt.write

    async def subscribe(self, uuid, callback):
        def twice(data):
            callback(data)
            asyncio.get_running_loop().call_later(0.003, callback, data)

        await self.gatt.subscribe(uuid, twice)


class Session(link.Session):
    """Takes all copies of an answer before the next request. Equal answers in a row are normal (an empty slot), so
    copies cannot be told from answers by their content."""

    copies = 1

    async def count_copies(self):
        await self.request(link.SYSTEM, install.INFO, bytes([install.STUB_SLOT]), install.INFO | 0xA000)
        await asyncio.sleep(0.3)
        while not self.frames.empty():
            self.copies += self.frames.get_nowait()[1] == install.INFO | 0xA000

    async def request(self, c1, c2, payload, expect, *args, **kwargs):
        reply = await super().request(c1, c2, payload, expect, *args, **kwargs)
        for _ in range(self.copies - 1):
            await self._copy(expect)
        return reply

    async def _copy(self, expect):
        try:
            async with asyncio.timeout(0.5):
                while (await self.frames.get())[1] != expect:
                    pass
        except TimeoutError:
            pass


async def find():
    """The address of the only CMF watch around. Never picks one of several."""
    found = await blegatt.scan(15.0)
    if len(found) != 1:
        raise ValueError(f"{len(found)} CMF watches around, need exactly one; is the phone's Bluetooth off?")
    return found[0][2]


async def deploy(args, packages):
    if args.watch:
        args.address = await find()
    transport = blegatt.gatt_over_ble(args.address) if args.address else h4.gatt_over_h4(args.hci_port)
    async with transport as gatt:
        session = Session()
        await session.open_channel(Twice(gatt) if os.environ.get("DOUBLE") else gatt)
        await session.count_copies()
        stub = await install.stub(session)
        print(f"stub {stub.version}, {install.MODEL_NAMES[stub.model]}, answers arrive x{session.copies}", flush=True)
        for path, data in packages:
            started = time.monotonic()
            slot = await install.install(session, data)
            print(f"{path.name}: installed in slot {'L' if slot == install.LOADER_SLOT else slot}, "
                  f"{len(data)} bytes in {time.monotonic() - started:.0f} s", flush=True)
        for slot, header in (await install.listing(session)).items():
            print(f"  {'L' if slot == install.LOADER_SLOT else slot}: {header.name} v{header.version}")


def main():
    parser = argparse.ArgumentParser(description="Installs packages on the watch over Bluetooth")
    where = parser.add_mutually_exclusive_group(required=True)
    where.add_argument("--watch", action="store_true", help="the only real watch around")
    where.add_argument("--address", help="Bluetooth address of a real watch")
    where.add_argument("--hci-port", type=int, help="port of radio/controller.py")
    parser.add_argument("package", nargs="*", type=Path)
    args = parser.parse_args()
    packages = [(path, path.read_bytes()) for path in args.package]
    # Parsed here so that a broken file stops everything before the first transfer.
    packages.sort(key=lambda item: package.parse(item[1]).kind != package.KIND_LOADER)
    try:
        asyncio.run(deploy(args, packages))
    except (TimeoutError, ConnectionError, ValueError, BleakError) as error:
        raise SystemExit(f"Failed: {error or 'the watch does not answer'}") from None


if __name__ == "__main__":
    main()
