"""Runs commands in the terminal app, which has to be open on the watch. Runs in the cmf-watch-sdk environment:

bin/sdk-env uv run --locked python ../../terminal/client.py --hci-port PORT [COMMAND...]
Each COMMAND is one line, e.g. battery "accent 3"; without any, asks for them. --address takes a real watch.
"""
import argparse
import asyncio
import secrets
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from photo.send import Link  # noqa: E402
from wp2apps import channel  # noqa: E402

LINE = channel.MSG_MAX - 6
STATUS = ["", "unknown command", "wrong arguments", "failed on the watch", "refused on the watch",
          "the watch is waiting for an answer to another command"]
DONE, BUSY = 0, 5
ASK_SECONDS = 30.0  # the watch itself gives up after 25


class Answer:
    """The pieces of one answer, in any order and more than once."""

    def __init__(self, number):
        self.number, self.pieces, self.end, self.waiting = number, {}, None, False

    def take(self, message):
        if len(message) < 6 or message[:1] != b"T" or struct.unpack_from("<I", message, 2)[0] != self.number:
            return
        kind = message[1:2]
        if kind == b"W":
            self.waiting = True
        elif kind == b"O" and len(message) > 8:
            self.pieces[struct.unpack_from("<H", message, 6)[0]] = message[8:]
        elif kind == b"E" and len(message) == 9:
            self.end = struct.unpack_from("<HB", message, 6)

    @property
    def text(self):
        """None while a piece is missing."""
        if self.end is None:
            return None
        whole = b"".join(piece for _, piece in sorted(self.pieces.items()))
        return whole.decode(errors="replace") if len(whole) == self.end[0] else None


async def ask(session, slot, line, on_wait=lambda: None, timeout=4.0, attempts=4):
    """(text, status). A lost message is asked for again; the watch runs the line once."""
    raw = line.encode()
    if len(raw) > LINE:
        raise ValueError(f"A command has at most {LINE} bytes")
    answer = Answer(secrets.randbits(32))
    for _ in range(attempts):
        await channel.send(session, b"TC" + struct.pack("<I", answer.number) + raw, slot)
        try:
            while answer.text is None:
                waited = answer.waiting
                answer.take((await channel.recv(session, ASK_SECONDS if waited else timeout)).data)
                if answer.waiting and not waited:
                    on_wait()
        except TimeoutError:
            answer.end = None
            continue
        return answer.text, answer.end[1]
    raise TimeoutError("No answer from the terminal. Is it open on the watch?")


async def run(args):
    link = Link(address=args.address, hci_port=args.hci_port, slot=args.slot, channel_key=True)
    failed = False
    try:
        session = await link.connect()

        async def one(line):
            text, status = await ask(session, args.slot, line, lambda: print("Confirm on the watch", file=sys.stderr))
            print(text, end="", flush=True)
            if status != DONE:
                print(STATUS[status] if status < len(STATUS) else f"status {status}", file=sys.stderr)
            return status == DONE

        for line in args.command:
            failed |= not await one(line)
        while not args.command:
            # In a thread, so that the link is still served while the prompt waits.
            try:
                line = (await asyncio.to_thread(input, "watch> ")).strip()
            except EOFError:
                break
            if line in ("exit", "quit"):
                break
            if line:
                try:
                    await one(line)
                except ValueError as error:
                    print(error, file=sys.stderr)
    except (TimeoutError, channel.NoApp) as error:
        raise SystemExit(str(error) or "The watch does not answer") from None
    finally:
        await link.drop()
    return failed


def main():
    parser = argparse.ArgumentParser(description="Runs commands in the terminal app on the watch")
    where = parser.add_mutually_exclusive_group(required=True)
    where.add_argument("--address", help="Bluetooth address of a real watch")
    where.add_argument("--hci-port", type=int, help="port of radio/controller.py")
    parser.add_argument("--slot", type=int, default=channel.ANY, help="the terminal's slot (default: the open app)")
    parser.add_argument("command", nargs="*")
    return asyncio.run(run(parser.parse_args()))


if __name__ == "__main__":
    sys.exit(main())
