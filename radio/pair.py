"""Pairs a made-up phone with the emulated watch and keeps its key for photo/send.py and bridge.py: pair.py PORT.

The patched firmware asks on the watch: compare the number and tap Yes. Also gives the watch a pairing secret, as
Nothing X does. Runs in the cmf-watch-sdk environment. Only for the emulator: on a real watch it would break the pairing.
"""
import asyncio
import secrets
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from radio import bonding  # noqa: E402
from wp2apps import link  # noqa: E402


async def show(number):
    print(f"Tap Yes on the watch if it shows {number // 1000:03} {number % 1000:03}", flush=True)
    return True


async def main(port):
    async with bonding.central(port) as phone:
        session = link.Session()
        await session.attach(phone)
        secret = secrets.token_hex(16)
        await session.at(f"AT SETSECRET {secret}")
        if secret.encode() not in await session.at("AT GETSECRET"):
            raise SystemExit("The watch did not keep the secret")
        try:
            key, _ = await phone.pair(bonding.SCREEN, show)
        except bonding.Refused as error:
            raise SystemExit(f"Not paired: {error}") from None
        bonding.KEY.touch(0o600)
        bonding.KEY.write_bytes(key)
        await asyncio.sleep(1)  # the watch notes the key a moment after the phone has it
        print("Paired")


asyncio.run(main(int(sys.argv[1])))
