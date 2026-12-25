"""A Bluetooth central that can pair: the test client for what the watch allows to whom.

Pairs with LE Secure Connections, comparing numbers or, without a screen, "just works". Needs cmf-watch-sdk's wp2apps.
"""
import asyncio
import secrets
import struct
from contextlib import asynccontextmanager
from pathlib import Path

from radio import cipher
from wp2apps import h4

ATT, SMP = 4, 6
LOOKUPS = range(0x04, 0x13, 2)  # requests to find or read something; each must be answered within 30 s
NOT_FOUND = 0x0A
ADDRESS = bytes([0x77, 0, 0, 0xCF, 0xCF, 0xC0])  # the phone's own, or the watch would not know it when it returns
KEY = Path(__file__).resolve().parent.parent / "local/phone.key"  # of the last approved pairing, written by pair.py
REQUEST, RESPONSE, CONFIRM, RANDOM, FAILED, SECURITY, PUBLIC_KEY, CHECK = 1, 2, 3, 4, 5, 0x0B, 0x0C, 0x0D
SCREEN, KEYBOARD, NO_SCREEN = 0x01, 0x02, 0x03  # what the phone says it has
BONDING, COMPARED, SECURE = 0x01, 0x04, 0x08


class Refused(Exception):
    pass


class Central(h4.Gatt):
    def __init__(self, reader, writer, mtu=h4.ATT_MTU):
        self.smp, self.pieces = asyncio.Queue(), b""
        self.own = self.peer = None
        super().__init__(reader, writer, mtu)

    async def command(self, opcode, params=b"", timeout=10.0):
        if opcode == 0x200D:  # the pairing covers both addresses
            self.peer = params[5:12]
            await super().command(0x2005, ADDRESS)
            self.own = b"\x01" + ADDRESS
            params = params[:12] + b"\x01" + params[13:]
        return await super().command(opcode, params, timeout)

    def _acl(self, head, data):
        self.pieces = data if head >> 12 & 3 == 2 else self.pieces + data
        if len(self.pieces) >= 4:
            size, channel = struct.unpack_from("<HH", self.pieces)
            if channel == SMP and len(self.pieces) == 4 + size:
                self.smp.put_nowait(self.pieces[4:])
            elif channel == ATT and len(self.pieces) == 4 + size and size and self.pieces[4] in LOOKUPS:
                # The watch looks for an iPhone's notification service. This phone has no services at all.
                handle = self.pieces[5:7] if len(self.pieces) >= 7 else bytes(2)
                self._l2cap(b"\x01" + self.pieces[4:5] + handle + bytes([NOT_FOUND]))
                return
        super()._acl(head, data)

    async def tell(self, code, body):
        data = struct.pack("<HHB", 1 + len(body), SMP, code) + body
        for i in range(0, len(data), self.acl_size):
            part = data[i:i + self.acl_size]
            self.writer.write(struct.pack("<BHH", 2, self.handle | bool(i) << 12, len(part)) + part)
        await self.writer.drain()

    async def hear(self, code, timeout=10.0):
        async with asyncio.timeout(timeout):
            while True:
                message = await self.smp.get()
                if message[0] == FAILED:
                    raise Refused(f"pairing failed with reason {message[1]:#04x}")
                if message[0] == code:
                    return message[1:]
                if message[0] != SECURITY:
                    raise Refused(f"expected message {code:#04x}, got {message.hex()}")

    async def pair(self, has, compare):
        """Returns the long-term key and whether the numbers were compared. compare(number) says what the user says."""
        asks = BONDING | SECURE | (0 if has == NO_SCREEN else COMPARED)
        request = bytes([has, 0, asks, 16, 0, 0])
        await self.tell(REQUEST, request)
        response = await self.hear(RESPONSE)
        if not response[2] & SECURE:
            raise Refused(f"no secure connections, response {response.hex()}")
        # IO capabilities 1 and 4 can show a number and take a yes
        compared = bool((asks | response[2]) & COMPARED and has == SCREEN and response[0] in (1, 4))

        private = cipher.private_key()
        x, y = cipher.multiply(private)
        await self.tell(PUBLIC_KEY, x.to_bytes(32, "little") + y.to_bytes(32, "little"))
        theirs = await self.hear(PUBLIC_KEY)
        point = int.from_bytes(theirs[:32], "little"), int.from_bytes(theirs[32:], "little")
        if not cipher.on_curve(point):
            raise Refused("the watch's key is not on the curve")
        ours, theirs = x.to_bytes(32), point[0].to_bytes(32)

        confirm = (await self.hear(CONFIRM))[::-1]
        mine = secrets.token_bytes(16)
        await self.tell(RANDOM, mine[::-1])
        random = (await self.hear(RANDOM))[::-1]
        if cipher.f4(theirs, ours, random, 0) != confirm:
            raise Refused("the watch's confirm value is wrong")
        if compared and not await compare(cipher.g2(ours, theirs, mine, random) % 1_000_000):
            await self.tell(FAILED, b"\x0c")
            raise Refused("the numbers were not accepted")

        shared = cipher.multiply(private, point)[0].to_bytes(32)
        a, b = (bytes([side[0]]) + side[:0:-1] for side in (self.own, self.peer))
        check_key, key = cipher.f5(shared, mine, random, a, b)
        zero = bytes(16)
        await self.tell(CHECK, cipher.f6(check_key, mine, random, zero, request[2::-1], a, b)[::-1])
        answer = (await self.hear(CHECK, 40.0))[::-1]  # comes after the user's answer on the watch
        if answer != cipher.f6(check_key, random, mine, zero, response[2::-1], b, a):
            raise Refused("the watch's key check is wrong")
        await self.encrypt(key)
        return key, compared

    async def encrypt(self, key):
        await self.command(0x2019, struct.pack("<H", self.handle) + bytes(10) + key[::-1])
        event = await self._event(lambda code, p: code in (0x05, 0x08, 0x30), 10.0)
        if event[0]:
            raise Refused(f"encryption failed with status {event[0]:#04x}")
        if len(event) == 4 and event[3] != 1:  # not "encryption on" but the reason of a disconnection
            raise Refused(f"the link was closed with reason {event[3]:#04x}")


@asynccontextmanager
async def central(port, name="cmf"):
    reader, writer = await asyncio.open_connection("127.0.0.1", port)
    link = Central(reader, writer)
    try:
        await link.connect(name)
        yield link
    finally:
        await link.close()


@asynccontextmanager
async def approved(port):
    """The phone that pair.py paired."""
    async with central(port) as link:
        try:
            await link.encrypt(KEY.read_bytes())
        except (OSError, Refused) as error:
            raise SystemExit(f"The watch does not know this phone, run radio/pair.py first: {error}") from None
        yield link
