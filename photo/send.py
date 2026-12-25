"""Sends photos to the gallery app, which has to be open on the watch. Runs in the cmf-watch-sdk environment:

bin/sdk-env uv run --locked python ../../photo/send.py --hci-port PORT PHOTO...
--list prints the ids of the photos on the watch, --delete ID removes one. --address takes a real watch.
"""
import argparse
import asyncio
import struct
import subprocess
import sys
import time
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from radio import bonding  # noqa: E402
from wp2apps import channel  # noqa: E402

PIXELS, SIDE, LIMIT, CHUNK = 1_000_000, 4096, 256 * 1024, 120  # what the gallery takes
REASONS = {1: "it arrived damaged", 2: "the watch cannot show it", 3: "no room on the watch", 4: "it is too big",
           5: "the watch lost the transfer", 6: "there is no such photo"}


def shrink(path):
    """Baseline JPEG that fits the watch."""
    result = subprocess.run(
        ["magick", f"{path}[0]", "-auto-orient", "-strip", "-resize", f"{PIXELS}@>", "-resize", f"{SIDE}x{SIDE}>", "-background", "black",
         "-alpha", "remove", "-colorspace", "sRGB", "-type", "TrueColor", "-interlace", "none", "-sampling-factor",
         "4:2:0", "-quality", "72", "-define", f"jpeg:extent={LIMIT - 4096}B", "jpg:-"], capture_output=True)
    if result.returncode or not 0 < len(result.stdout) <= LIMIT:
        raise SystemExit(f"Cannot convert {path}: {result.stderr.decode(errors='replace').strip()}")
    return result.stdout


class Link(channel.Channel):
    """On a real watch the system keeps the pairing; in the emulator radio/pair.py does."""

    def _transport(self):
        return bonding.approved(self.hci_port) if self.hci_port else super()._transport()


class Gallery:
    def __init__(self, session, slot):
        self.session, self.slot = session, slot
        self.pipe = channel.Pipe(session, slot)

    async def ask(self, request, timeout=15.0, attempts=3):
        for attempt in range(attempts):
            await self.pipe.send([request])
            try:
                reply = (await channel.recv(self.session, timeout)).data
            except TimeoutError:
                continue
            if reply[:2] == b"PF":
                raise SystemExit(f"Refused: {REASONS.get(reply[2], reply[2])}")
            return reply
        raise SystemExit("No answer from the gallery. Is it open on the watch?")

    async def send(self, photo):
        """Returns the photo's id on the watch."""
        reply = await self.ask(b"PB" + struct.pack("<II", len(photo), zlib.crc32(photo)))
        while reply[:2] == b"PN":
            start = struct.unpack_from("<I", reply, 2)[0]
            await self.pipe.stream([b"PD" + struct.pack("<I", at) + photo[at:at + CHUNK]
                                    for at in range(start, len(photo), CHUNK)])
            reply = await self.ask(b"PE")
        if reply[:2] != b"PS":
            raise SystemExit(f"Unexpected answer {reply.hex()}")
        return reply[2]


async def run(args, photos):
    link = Link(address=args.address, hci_port=args.hci_port, slot=args.slot, channel_key=True)
    try:
        gallery = Gallery(await link.connect(), args.slot)
        for path, photo in photos:
            started = time.monotonic()
            number = await gallery.send(photo)
            seconds = time.monotonic() - started
            print(f"{path}: photo {number}, {len(photo)} bytes in {seconds:.1f} s "
                  f"({len(photo) / seconds / 1000:.1f} KB/s, {gallery.pipe.refused} frames resent)")
        for number in args.delete:
            await gallery.ask(b"PX" + bytes([number]))
            print(f"Photo {number} deleted")
        if args.list:
            print("On the watch:", *(await gallery.ask(b"PL"))[2:])
    finally:
        await link.drop()


def main():
    parser = argparse.ArgumentParser(description="Sends photos to the gallery app on the watch")
    where = parser.add_mutually_exclusive_group(required=True)
    where.add_argument("--address", help="Bluetooth address of a real watch")
    where.add_argument("--hci-port", type=int, help="port of radio/controller.py")
    parser.add_argument("--slot", type=int, default=channel.ANY, help="the gallery's slot (default: the open app)")
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--delete", type=int, action="append", default=[], metavar="ID")
    parser.add_argument("photo", nargs="*")
    args = parser.parse_args()
    asyncio.run(run(args, [(path, shrink(path)) for path in args.photo]))


if __name__ == "__main__":
    sys.exit(main())
