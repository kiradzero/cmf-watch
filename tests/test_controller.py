import asyncio
import struct
import unittest

from radio import cipher
from radio.controller import Air

KEY, OTHER = bytes(range(16)), bytes(16)


class Peer:
    """A host reduced to raw commands and the events they cause."""

    def __init__(self, reader, writer):
        self.reader, self.writer = reader, writer

    def send(self, opcode, body=b""):
        self.writer.write(struct.pack("<BHB", 1, opcode, len(body)) + body)

    async def event(self, code, part=None):
        async with asyncio.timeout(2):
            while True:
                _, found, size = await self.reader.readexactly(3)
                body = await self.reader.readexactly(size)
                if found == code and part in (None, body[0]):
                    return body


class ControllerTest(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self):
        server = await asyncio.start_server(Air().join, "127.0.0.1", 0)
        port = server.sockets[0].getsockname()[1]
        self.watch, self.phone = [Peer(*await asyncio.open_connection("127.0.0.1", port)) for _ in range(2)]
        self.watch.send(0x1009)
        address = (await self.watch.event(0x0E))[4:]
        self.watch.send(0x200A, b"\x01")
        await self.watch.event(0x0E)
        self.phone.send(0x200D, bytes(5) + b"\0" + address + bytes(13))
        self.handle = (await self.phone.event(0x3E, 1))[2:4]
        await self.watch.event(0x3E, 1)

        def close():
            for peer in self.watch, self.phone:
                peer.writer.close()
            server.close()
        self.addCleanup(close)

    async def ask(self, key):
        self.phone.send(0x2019, self.handle + bytes(10) + key)
        self.assertEqual((await self.watch.event(0x3E, 5))[1:3], self.handle)

    async def test_same_key_encrypts_and_then_refreshes(self):
        for code, end in (0x08, b"\x01"), (0x30, b""):
            await self.ask(KEY)
            self.watch.send(0x201A, self.handle + KEY)
            for peer in self.watch, self.phone:
                self.assertEqual(await peer.event(code), b"\0" + self.handle + end)

    async def test_different_keys_end_the_connection(self):
        await self.ask(KEY)
        self.watch.send(0x201A, self.handle + OTHER)
        for peer in self.watch, self.phone:
            self.assertEqual(await peer.event(0x05), b"\0" + self.handle + b"\x3d")

    async def test_unknown_key_is_reported(self):
        await self.ask(KEY)
        self.watch.send(0x201B, self.handle)
        self.assertEqual(await self.phone.event(0x08), b"\x06" + self.handle + b"\0")

    async def test_both_sides_derive_the_same_secret(self):
        points = []
        for peer in self.watch, self.phone:
            peer.send(0x2025)
            points.append((await peer.event(0x3E, 8))[2:])
        secrets = []
        for peer, point in zip((self.watch, self.phone), reversed(points)):
            peer.send(0x2026, point)
            secrets.append(await peer.event(0x3E, 9))
        self.assertEqual(secrets[0], secrets[1])
        self.watch.send(0x2026, bytes(64))
        self.assertNotEqual((await self.watch.event(0x3E, 9))[1], 0)

    async def test_block_encryption_is_little_endian(self):
        self.phone.send(0x2017, KEY[::-1] + bytes.fromhex("00112233445566778899aabbccddeeff")[::-1])
        self.assertEqual((await self.phone.event(0x0E))[4:][::-1],
                         cipher.aes(KEY, bytes.fromhex("00112233445566778899aabbccddeeff")))
