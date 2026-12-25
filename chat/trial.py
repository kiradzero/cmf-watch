"""The chat app in the emulator against the phone app's own code: trial.py PORT RUN. Exits 1 if a check fails.

Runs WatchChatTest of custom-claude (its checkout in CUSTOM_CLAUDE, default next to this one) and uses the watch as a
person would. Runs in the cmf-watch-sdk environment. FIXTURES must have the chat in slot 0 with its dictionaries
(bin/prepare), APP is the patched firmware. PORT to PORT + 3 are taken. Pictures of each screen are left in RUN.
"""
import asyncio
import os
import signal
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
from radio import bonding, bridge  # noqa: E402
from radio.trial import YES as PAIR_YES, Trial  # noqa: E402

FIRST_APP = (233, 128)
MIDDLE = (233, 233)
OK, SPACE = (384, 366), (233, 366)
FORWARD, BACK = -80, 80
BUTTONS = {"аб": (233, 145), "евдг": (385, 145), "илкзйж": (78, 219), "нм": (233, 219), "осрп": (388, 219),
           "ту": (79, 293), "чшхцщф": (233, 293), "яьыэюъ": (387, 293), " ": SPACE}
TYPED = "объясни это короче"


async def use(trial, connected):
    watch = trial.watch

    async def snap(name, after=1.0):
        await asyncio.sleep(after)
        watch.snap(name)

    watch.crown()
    await snap("0-apps", 2)
    watch.tap(*FIRST_APP)
    await snap("1-alone", 3)
    await connected.wait()
    await snap("2-answer", 6)
    watch.turn(FORWARD)
    watch.turn(FORWARD)
    await snap("3-scrolled")
    for y in range(330, 230, -10):
        watch.send(f"t 1 233 {y}")
    watch.snap("31-dragged")
    watch.send("t 0 233 230")
    await snap("32-thrown")
    watch.tap(*MIDDLE)
    await snap("33-tapped")
    watch.crown()
    await asyncio.sleep(1)
    for _ in range(3):
        for _ in range(25):
            watch.turn(BACK)
        await asyncio.sleep(1)
    await snap("34-top", 2)
    for _ in range(3):
        for _ in range(25):
            watch.turn(FORWARD)
        await asyncio.sleep(1)
    await snap("35-end", 2)
    watch.tap(*MIDDLE)
    await snap("4-keyboard")
    watch.turn(FORWARD)
    await snap("5-ready")
    watch.tap(*OK)
    await snap("6-sent", 0.3)
    await snap("7-working", 2)
    await snap("8-answered", 5)
    watch.tap(*MIDDLE)
    await asyncio.sleep(1)
    for letter in TYPED:
        watch.tap(*next(at for letters, at in BUTTONS.items() if letter in letters))
    await snap("9-typed")
    watch.tap(*OK)
    await snap("10-answered", 7)
    watch.tap(*MIDDLE)
    await asyncio.sleep(1)
    watch.turn(BACK)
    await snap("11-stop")
    watch.tap(*OK)
    await snap("12-stopped", 3)


async def trial_run(trial):
    phone_app = Path(os.environ.get("CUSTOM_CLAUDE", ROOT.parent / "custom-claude")) / "app"
    connected = asyncio.Event()

    async def serve(reader, writer):
        connected.set()
        await bridge.serve(gatt, reader, writer)

    async with bonding.central(trial.port) as gatt:
        await trial.ask(gatt)
        trial.check("pairing with a yes", await trial.pair(gatt, bonding.SCREEN, PAIR_YES), "compared")
        async with await asyncio.start_server(serve, "127.0.0.1", trial.port + 3):
            with (trial.run / "gradle.log").open("wb") as log:
                test = await asyncio.create_subprocess_exec(
                    phone_app / "gw", "testDebugUnitTest", "--rerun", "--no-daemon", "--tests", "*WatchChatTest",
                    stdout=log, stderr=log, start_new_session=True,
                    env=os.environ | {"WATCH_CHAT": str(trial.port + 3), "WATCH_EXPECT": f"да|{TYPED}|STOP"})
            user = asyncio.create_task(use(trial, connected))
            try:
                code = await asyncio.wait_for(test.wait(), 120)
            except TimeoutError:
                os.killpg(test.pid, signal.SIGKILL)
                code = "a hang"
            user.cancel()
            trial.check("the phone heard what was said on the watch", code, 0)


def main():
    trial = Trial(int(sys.argv[1]), Path(sys.argv[2]).resolve())
    try:
        trial.watch.sleep(9)
        asyncio.run(trial_run(trial))
    finally:
        trial.close()
    return trial.failed > 0


if __name__ == "__main__":
    sys.exit(main())
