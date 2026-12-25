"""The terminal app in the emulator, by touch and over virtual Bluetooth: trial.py SCENARIO PORT RUN.

Exits 1 if a check fails. Scenarios: `commands` (all of them, the menu, a yes and a no) and `trouble` (repeated and
overlapping commands, a tap too early, no answer on the watch, a new connection).

Runs in the cmf-watch-sdk environment. FIXTURES must have the terminal in slot 0 (bin/prepare), APP is the patched
firmware. PORT, PORT + 1 and PORT + 2 are taken, as in radio/trial.py. Pictures of each screen are left in RUN.
"""
import asyncio
import contextlib
import io
import struct
import sys
from argparse import Namespace
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
from radio import bonding  # noqa: E402
from radio.trial import YES as PAIR_YES, Trial  # noqa: E402
from terminal import client  # noqa: E402
from wp2apps import channel, link  # noqa: E402

FIRST_APP = (233, 128)
MIDDLE = (233, 233)
NO, YES = (148, 320), (318, 320)


@contextlib.asynccontextmanager
async def opened(trial):
    """A session of an approved phone with the terminal open."""
    watch = trial.watch
    async with bonding.central(trial.port) as phone:
        trial.check("a stranger is refused", await trial.ask(phone), "UNTRUSTED")
        trial.check("pairing with a yes", await trial.pair(phone, bonding.SCREEN, PAIR_YES), "compared")
        session = link.Session()
        await session.open_channel(phone)
        watch.crown()
        await asyncio.sleep(2)
        watch.snap("apps")
        watch.tap(*FIRST_APP)
        await asyncio.sleep(2)
        watch.snap("open")
        trial.check("the app runs", (await channel.ping(session)).running_slot, 0)
        yield session


async def commands(trial):
    watch = trial.watch

    async def ask(line, tap=None):
        def confirm():
            async def later():
                await asyncio.sleep(1.5)
                watch.snap(f"ask-{line.replace(' ', '-')}")
                watch.tap(*tap)
            asyncio.get_running_loop().create_task(later())

        text, status = await client.ask(session, channel.ANY, line, confirm)
        print(f"     {line!r}: {status} {text!r}")
        return text, status

    async with opened(trial) as session:
        for line in ("fetch", "battery", "time", "uptime", "mem", "storage", "face", "buzz", "help"):
            trial.check(line, (await ask(line))[1], 0)
        await ask("fetch")
        await asyncio.sleep(1)
        watch.snap("fetch")
        trial.check("apps lists itself", "terminal v" in (await ask("apps"))[0], True)
        trial.check("echo", await ask("echo hello  watch"), ("hello  watch\n", 0))
        trial.check("an unknown command", (await ask("reboot"))[1], 1)
        trial.check("wrong arguments", (await ask("accent red"))[1], 2)
        await asyncio.sleep(1)
        watch.snap("log")
        watch.turn(80)
        await asyncio.sleep(1)
        watch.snap("scrolled")

        before = (await ask("accent"))[0].splitlines()[0]
        trial.check("a change with a no", (await ask("accent 3", NO))[1], 4)
        trial.check("changes nothing", (await ask("accent"))[0].splitlines()[0], before)
        text, status = await ask("accent 3", YES)
        trial.check("a change with a yes", status, 0)
        trial.check("is seen afterwards", (await ask("accent"))[0].splitlines()[0], text.strip())
        trial.check("and goes back", (await ask("accent face", YES))[1], 0)

        watch.tap(*MIDDLE)
        await asyncio.sleep(1)
        watch.snap("menu")
        watch.tap(*MIDDLE)
        await asyncio.sleep(1)
        watch.snap("picked")
        watch.crown()
        await asyncio.sleep(2)
        trial.check("the crown press leaves the app", (await channel.ping(session)).running_slot, 0xFF)


async def trouble(trial):
    watch = trial.watch

    async def tell(number, line):
        await channel.send(session, b"TC" + struct.pack("<I", number) + line)

    async def hear(timeout=4.0):
        return (await channel.recv(session, timeout)).data

    async with opened(trial) as session:
        answers = []
        for _ in range(2):
            await tell(7, b"uptime")
            answers.append((await hear(), await hear()))
            await asyncio.sleep(1.5)  # running it again would show another second
        trial.check("a repeated command answers the same", answers[1], answers[0])
        await tell(8, b"accent 3")
        trial.check("a change waits", await hear(), b"TW" + struct.pack("<I", 8))
        watch.tap(*YES)  # before anyone could have read the question
        await tell(9, b"battery")
        trial.check("another command meanwhile is told so", await hear(), b"TE" + struct.pack("<IHB", 9, 0, 5))
        await tell(8, b"accent 3")
        trial.check("asking again keeps the question", await hear(), b"TW" + struct.pack("<I", 8))
        trial.check("silence is a no", await hear(35.0), b"TE" + struct.pack("<IHB", 8, 0, 4))
        text, _ = await client.ask(session, channel.ANY, "accent")
        trial.check("nothing changed", "from face" in text, True)

    bonding.KEY = trial.run / "phone.key"
    bonding.KEY.touch(0o600)
    bonding.KEY.write_bytes(trial.key)
    sys.stdin, printed = io.StringIO("echo one\nreboot\n\necho two\nexit\n"), io.StringIO()
    with contextlib.redirect_stdout(printed):
        await client.run(Namespace(address=None, hci_port=trial.port, slot=channel.ANY, command=[]))
    trial.check("the prompt works after reconnecting", printed.getvalue().replace("watch> ", ""),
                "one\nunknown, try help\ntwo\n")


def main():
    trial = Trial(int(sys.argv[2]), Path(sys.argv[3]).resolve())
    try:
        trial.watch.sleep(9)
        asyncio.run({"commands": commands, "trouble": trouble}[sys.argv[1]](trial))
    finally:
        trial.close()
    return trial.failed > 0


if __name__ == "__main__":
    sys.exit(main())
