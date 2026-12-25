"""A virtual Bluetooth LE controller: hosts that connect to its TCP port (H4) can find and reach each other.

controller.py PORT. QEMU joins with `emu run --hci-port PORT`, cmf-watch-sdk tools with `--hci-port PORT`.
Enough of HCI for legacy advertising, scanning, connections, data and link encryption. Encryption is an agreement on
the key: data between hosts stays plain. No classic Bluetooth and no radio timing, so transfer speeds seen here say
nothing about a real watch.
"""
import asyncio
import os
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from radio import cipher  # noqa: E402

COMPLETE, STATUS, LE = 0x0E, 0x0F, 0x3E
OK, UNKNOWN_CONNECTION, REMOTE_USER_ENDED, LOCAL_HOST_ENDED, REFUSED = 0x00, 0x02, 0x13, 0x16, 0x0C
KEY_MISSING, WRONG_KEY = 0x06, 0x3D
ACL_BYTES, ACL_PACKETS = 251, 8
INTERVAL, LATENCY, SUPERVISION = 24, 0, 200
# Every command up to octet 32, then the two for secure connection keys; the rest is extended advertising.
COMMANDS = b"\xff" * 33 + b"\0\x06" + bytes(29)
# Classic and LE both supported. The firmware refuses a controller that says "BR/EDR not supported".
FEATURES = bytes([0xFF, 0xFF, 0x8F, 0xFE, 0x5B, 0xFF, 0x59, 0x87])

REPLIES = {
    0x1001: bytes([0x09, 0, 0, 0x09, 0xFF, 0xFF, 0, 0]),
    0x1002: COMMANDS,
    0x1003: FEATURES,
    0x1005: struct.pack("<HBHH", 1021, 64, ACL_PACKETS, 0),
    0x2002: struct.pack("<HB", ACL_BYTES, ACL_PACKETS),
    0x2003: b"\x01" + bytes(7),
    0x2007: b"\0",
    0x200F: b"\x08",
    0x201C: b"\xff\xff\xff\xff\xff\x03\0\0",
    0x202A: b"\x08",
    0x202F: struct.pack("<HHHH", ACL_BYTES, 2120, ACL_BYTES, 2120),
}


class Host:
    """The controller as one of its hosts sees it."""

    def __init__(self, air, reader, writer):
        self.air, self.reader, self.writer = air, reader, writer
        self.address = bytes([len(air.hosts) + 1, 0, 0, 0xCF, 0xCF, 0xC0])
        self.random = self.address
        self.own_type, self.kind = 0, 0
        self.advertising = self.scanning = False
        self.advert = self.scan_response = b""
        self.peers = {}  # handle -> Host
        self.credit = None  # data packets the host has room for, if it asked for flow control
        self.waiting = []
        self.private = None
        self.asked = {}  # handle -> key of the encryption request that waits for the peer's key
        self.encrypted = set()

    def event(self, code, body):
        self.writer.write(bytes([4, code, len(body)]) + body)

    def complete(self, opcode, status=OK, body=b""):
        self.event(COMPLETE, struct.pack("<BHB", ACL_PACKETS, opcode, status) + body)

    def accept(self, opcode, status=OK):
        self.event(STATUS, struct.pack("<BBH", status, ACL_PACKETS, opcode))

    def deliver(self, packet):
        self.waiting.append(packet)
        self.flush()

    def flush(self):
        while self.waiting and self.credit != 0:
            self.writer.write(self.waiting.pop(0))
            if self.credit:
                self.credit -= 1

    async def run(self):
        while True:
            kind = (await self.reader.readexactly(1))[0]
            if kind == 1:
                opcode, size = struct.unpack("<HB", await self.reader.readexactly(3))
                self.command(opcode, await self.reader.readexactly(size))
            elif kind == 2:
                head, size = struct.unpack("<HH", await self.reader.readexactly(4))
                self.data(head, await self.reader.readexactly(size))
            else:
                raise ConnectionError(f"Unexpected H4 packet type {kind}")
            await self.writer.drain()

    def data(self, head, body):
        handle = head & 0xFFF
        peer = self.peers.get(handle)
        if peer:
            # Towards a host the first fragment is marked 2, whichever way the sender marked it.
            boundary = 1 if head >> 12 & 3 == 1 else 2
            peer.deliver(struct.pack("<BHH", 2, handle | boundary << 12, len(body)) + body)
        self.event(0x13, struct.pack("<BHH", 1, handle, 1))

    def command(self, opcode, p):
        handler = getattr(self, f"on_{opcode:04x}", None)
        if handler:
            handler(opcode, p)
        elif opcode in REPLIES:
            self.complete(opcode, OK, REPLIES[opcode])
        else:
            print(f"host {self.address[0]}: plain success for {opcode:#06x} {p.hex()}", flush=True)
            self.complete(opcode, OK, p[:2] + bytes(8))

    def on_0c03(self, opcode, p):
        self.advertising = self.scanning = False
        self.complete(opcode)

    def on_1009(self, opcode, p):
        self.complete(opcode, OK, self.address)

    def on_1004(self, opcode, p):
        self.complete(opcode, OK, bytes([p[0], 1]) + (FEATURES if p[0] == 0 else b"\x07" + bytes(7)))

    def on_0c33(self, opcode, p):
        self.credit = struct.unpack_from("<H", p, 3)[0]
        self.complete(opcode)

    def on_0c31(self, opcode, p):
        if not p[0]:
            self.credit = None
        self.complete(opcode)

    def on_0c35(self, opcode, p):  # has no reply
        if self.credit is not None:
            self.credit += sum(struct.unpack_from("<H", p, 3 + 4 * i)[0] for i in range(p[0]))
            self.flush()

    def on_2005(self, opcode, p):
        self.random = p
        self.complete(opcode)

    def on_2006(self, opcode, p):
        self.kind, self.own_type = p[4], p[5]
        self.complete(opcode)

    def on_2008(self, opcode, p):
        self.advert = p[1:1 + p[0]]
        self.complete(opcode)

    def on_2009(self, opcode, p):
        self.scan_response = p[1:1 + p[0]]
        self.complete(opcode)

    def on_200a(self, opcode, p):
        self.advertising = bool(p[0])
        self.complete(opcode)

    def on_200b(self, opcode, p):
        self.complete(opcode)

    def on_200c(self, opcode, p):
        self.scanning = bool(p[0])
        self.complete(opcode)

    def on_2018(self, opcode, p):
        self.complete(opcode, OK, os.urandom(8))

    def on_2022(self, opcode, p):
        self.complete(opcode, OK, p[:2])

    def on_air(self):
        """Address type and address of the host's advertisements."""
        return (1, self.random) if self.own_type & 1 else (0, self.address)

    def on_200d(self, opcode, p):
        self.accept(opcode)
        self.own_type = p[12]
        self.air.connect(self, (p[5], p[6:12]))

    def on_2017(self, opcode, p):
        self.complete(opcode, OK, cipher.aes(p[15::-1], p[:15:-1])[::-1])

    def on_2025(self, opcode, p):
        self.accept(opcode)
        self.private = cipher.private_key()
        x, y = cipher.multiply(self.private)
        self.event(LE, b"\x08\0" + x.to_bytes(32, "little") + y.to_bytes(32, "little"))

    def on_2026(self, opcode, p):
        self.accept(opcode)
        point = int.from_bytes(p[:32], "little"), int.from_bytes(p[32:], "little")
        if self.private and cipher.on_curve(point):
            self.event(LE, b"\x09\0" + cipher.multiply(self.private, point)[0].to_bytes(32, "little"))
        else:
            self.event(LE, b"\x09\x12" + b"\xff" * 32)

    def on_2019(self, opcode, p):
        handle = struct.unpack_from("<H", p)[0]
        peer = self.peers.get(handle)
        self.accept(opcode, OK if peer else UNKNOWN_CONNECTION)
        if peer:
            self.asked[handle] = p[12:]
            peer.event(LE, b"\x05" + p[:12])

    def on_201a(self, opcode, p):
        handle = struct.unpack_from("<H", p)[0]
        peer = self.peers.get(handle)
        key = peer and peer.asked.pop(handle, None)
        self.complete(opcode, OK if key else REFUSED, p[:2])
        if key == p[2:]:
            for host in self, peer:
                if handle in host.encrypted:
                    host.event(0x30, b"\0" + p[:2])
                else:
                    host.encrypted.add(handle)
                    host.event(0x08, b"\0" + p[:2] + b"\x01")
        elif key:
            self.air.disconnect(self, handle, WRONG_KEY, WRONG_KEY)

    def on_201b(self, opcode, p):
        handle = struct.unpack_from("<H", p)[0]
        peer = self.peers.get(handle)
        self.complete(opcode, OK, p[:2])
        if peer and peer.asked.pop(handle, None):
            peer.event(0x08, bytes([KEY_MISSING]) + p[:2] + b"\0")

    def on_200e(self, opcode, p):
        self.complete(opcode, REFUSED)

    def on_2013(self, opcode, p):
        self.accept(opcode)
        handle, _, interval, latency, timeout = struct.unpack_from("<HHHHH", p)
        for host in (self, self.peers.get(handle)):
            if host:
                host.event(LE, struct.pack("<BBHHHH", 3, OK, handle, interval, latency, timeout))

    def on_2016(self, opcode, p):
        self.accept(opcode)
        self.event(LE, b"\x04\0" + p[:2] + bytes(8))

    def on_041d(self, opcode, p):
        self.accept(opcode)
        self.event(0x0C, b"\0" + p[:2] + bytes([9, 0xFF, 0xFF, 0, 0]))

    def on_0406(self, opcode, p):
        handle = struct.unpack_from("<H", p)[0]
        self.accept(opcode, OK if handle in self.peers else UNKNOWN_CONNECTION)
        self.air.disconnect(self, handle, p[2])


class Air:
    def __init__(self):
        self.hosts = []
        self.handles = iter(range(1, 0xEFF))

    async def join(self, reader, writer):
        host = Host(self, reader, writer)
        self.hosts.append(host)
        try:
            await host.run()
        except (asyncio.IncompleteReadError, ConnectionError):
            pass
        finally:
            self.hosts.remove(host)
            for handle in list(host.peers):
                self.disconnect(host, handle, REMOTE_USER_ENDED)
            writer.close()

    def connect(self, central, target):
        peripheral = next((h for h in self.hosts if h is not central and h.advertising and h.on_air() == target), None)
        if not peripheral:
            return  # as on the air: nothing happens until the target advertises
        peripheral.advertising = False
        handle = next(self.handles)
        for host, peer, role in ((central, peripheral, 0), (peripheral, central, 1)):
            host.peers[handle] = peer
            kind, address = peer.on_air()
            host.event(LE, struct.pack("<BBHBB6sHHHB", 1, OK, handle, role, kind, address, INTERVAL, LATENCY,
                                       SUPERVISION, 0))

    def disconnect(self, host, handle, reason, own_reason=LOCAL_HOST_ENDED):
        peer = host.peers.pop(handle, None)
        if peer:
            peer.peers.pop(handle, None)
            for side in host, peer:
                side.asked.pop(handle, None)
                side.encrypted.discard(handle)
            peer.event(0x05, struct.pack("<BHB", OK, handle, reason))
            host.event(0x05, struct.pack("<BHB", OK, handle, own_reason))

    async def advertise(self):
        while True:
            await asyncio.sleep(0.1)
            for source in self.hosts:
                if not source.advertising:
                    continue
                kind, address = source.on_air()
                for scanner in self.hosts:
                    if scanner is source or not scanner.scanning:
                        continue
                    for report, data in ((source.kind, source.advert), (4, source.scan_response)):
                        scanner.event(LE, bytes([2, 1, report, kind]) + address + bytes([len(data)]) + data + b"\xc4")


async def main(port):
    air = Air()
    async with await asyncio.start_server(air.join, "127.0.0.1", port) as server:
        await asyncio.gather(server.serve_forever(), air.advertise())


if __name__ == "__main__":
    try:
        asyncio.run(main(int(sys.argv[1])))
    except KeyboardInterrupt:
        pass
