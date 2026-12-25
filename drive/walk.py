"""Boots the emulator headless and plays a scripted walk: walk.py OUTPUT STEP...

Steps: `wait REGEX` for a new UART match, `sleep SECONDS` of guest time, `tap X Y`, `crown` (press), `turn DELTA`,
`swipe X0 Y0 X1 Y1`, `snap NAME`, `spawn COMMAND` (in the background, output in OUTPUT/spawn.log).
Environment as for bin/emu (APP, FIXTURES), plus EMU_ARGS: more `emu run` arguments.
"""
import os
import re
import shlex
import signal
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STAMP = re.compile(rb"^\[(\d+)\]", re.M)


class Watch:
    def __init__(self, run):
        self.run = run
        self.seen = 0
        self.log = open(f"{run}.out", "wb")
        self.process = subprocess.Popen([ROOT / "bin/emu", "--headless", "--seconds", "600", "--output", run,
                                         *shlex.split(os.environ.get("EMU_ARGS", ""))],
                                        stdout=self.log, stderr=self.log, start_new_session=True)

    def close(self):
        # The CLI and QEMU share the session that this process started.
        if self.process.poll() is None:
            os.killpg(self.process.pid, signal.SIGTERM)
            self.process.wait(20)

    def until(self, condition, timeout, what):
        end = time.monotonic() + timeout
        while not (value := condition()):
            if self.process.poll() is not None:
                raise SystemExit(f"The emulator exited, see {self.run}.out")
            if time.monotonic() > end:
                raise SystemExit(f"Timed out: {what}")
            time.sleep(0.05)
        return value

    def uart(self):
        path = self.run / "uart0.log"
        return path.read_bytes() if path.is_file() else b""

    def clock(self):
        stamps = STAMP.findall(self.uart()[-20000:])
        return int(stamps[-1]) if stamps else 0

    def send(self, *lines):
        for line in lines:
            with (self.run / "input.txt").open("a") as out:
                out.write(line + "\n")
            time.sleep(0.15)

    def wait(self, *words):
        pattern = " ".join(words)
        match = self.until(lambda: re.compile(pattern.encode()).search(self.uart(), self.seen), 60, pattern)
        self.seen = match.end()

    def sleep(self, seconds):
        # Guest log lines are about a second apart, so this rounds up.
        target = self.clock() + float(seconds) * 1000
        self.until(lambda: self.clock() >= target, 60, f"{seconds} s of guest time")

    def tap(self, x, y):
        self.send(f"t 1 {x} {y}", f"t 0 {x} {y}")

    def crown(self):
        self.send("c 1", "c 0")

    def turn(self, delta):
        self.send(f"r {delta}")

    def swipe(self, x0, y0, x1, y1):
        x0, y0, x1, y1 = map(int, (x0, y0, x1, y1))
        self.send(*(f"t 1 {x0 + (x1 - x0) * i // 4} {y0 + (y1 - y0) * i // 4}" for i in range(5)), f"t 0 {x1} {y1}")

    def spawn(self, *words):
        with (self.run / "spawn.log").open("ab") as log:
            subprocess.Popen(words, stdout=log, stderr=log, cwd=ROOT)

    def snap(self, name):
        (self.run / f"{name}.ppm").write_bytes((self.run / "frame.ppm").read_bytes())


def main():
    watch = Watch(Path(sys.argv[1]).resolve())
    try:
        for step in sys.argv[2:]:
            word, *arguments = step.split()
            if word not in ("wait", "sleep", "tap", "crown", "turn", "swipe", "snap", "spawn"):
                raise SystemExit(f"Unknown step: {step}")
            getattr(watch, word)(*arguments)
    finally:
        watch.close()


if __name__ == "__main__":
    main()
