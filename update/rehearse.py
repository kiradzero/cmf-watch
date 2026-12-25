"""Sends a firmware package to the emulated watch over virtual Bluetooth, the way the real one would get it.

rehearse.py pair OUTPUT                                      a stock watch with a made-up secret: OUTPUT/nor.bin
rehearse.py IMAGE OUTPUT --nor NOR --rom ROM [--cut BYTES | --damage OFFSET [--then IMAGE]]

Runs in the cmf-watch-utils environment. The firmware loads the secret at boot, hence two runs. ROM is OUTPUT/run/compat.bin
of the pairing run.
A whole transfer ends with the watch asking for the install reboot; the install itself is cmf-watch-utils' model of the
bootloader, written to OUTPUT/install/nor.bin
(emulator-only-nor.bin skips first-time setup). --cut drops the link after that many bytes, --damage makes
the watch refuse the package; both save OUTPUT/nor.bin and the screen.
"""
import argparse
import asyncio
import os
import re
import signal
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path
from types import SimpleNamespace

from cmf_watch_utils.emu import image, recovery, stock_ota
from cmf_watch_utils.emu.hci import virtual_gatt
from cmf_watch_utils.emu.preview import watch_face_preview
from cmf_watch_utils.emu.pairing import provision
from cmf_watch_utils.emu.profiles import PROFILES
from cmf_watch_utils.emu.vm import Qmp

ROOT = Path(__file__).resolve().parent.parent
PROFILE = PROFILES["wp3-stock"]
STOCK_VERSION = "0100014d"
HCI = int(os.environ.get("HCI_PORT", 33780))
QMP, GDB = HCI + 1, HCI + 2
LAUNCH_DECISION, RESOURCE_MISMATCH = 0x1003C308, 0x3802343C


class Cut(Exception):
    pass


class CutOta(stock_ota.VirtualOta):
    limit = None

    async def send_data(self, off, ln):
        await super().send_data(off, ln)
        if self.limit and self.served_bytes >= self.limit:
            raise Cut


stock_ota.VirtualOta = CutOta


def save_nor(target, booted):
    """Saves the running flash with the app as it was booted: the emulator's ROM patches the running copy."""
    with socket.create_connection(("127.0.0.1", QMP), timeout=10) as conn, conn.makefile("rwb", buffering=0) as stream:
        qmp = Qmp(stream)
        qmp.request("stop")
        qmp.request("pmemsave", val=0x11000000, size=PROFILE.model.nor_bytes, filename=str(target))
        qmp.quit()
    nor = bytearray(target.read_bytes())
    PROFILE.model.app.stage(nor, PROFILE.model.app.read(booted.read_bytes()))
    target.write_bytes(nor)


def force_update_screen():
    """Sets the flag stock sets itself when resource versions do not match, just before it is read."""
    for _ in range(100):
        try:
            socket.create_connection(("127.0.0.1", GDB), timeout=1).close()
            break
        except OSError:
            time.sleep(0.1)
    commands = (f"target remote 127.0.0.1:{GDB}", f"break *{LAUNCH_DECISION:#x}", "continue",
                f"set *(unsigned int*){RESOURCE_MISMATCH:#x} = 1", "detach")
    subprocess.run([ROOT / "bin/gdb", "-batch", *(part for line in commands for part in ("-ex", line))],
                   check=True, timeout=40, stdout=subprocess.DEVNULL)


async def pair():
    for attempt in range(3):  # the watch may not advertise yet
        try:
            return await provision(HCI, "cmf")
        except TimeoutError:
            if attempt == 2:
                raise


async def send(data):
    args = SimpleNamespace(version=STOCK_VERSION, packet_delay=0.002, flash=True, timeout=60)
    async with virtual_gatt(HCI, "cmf") as client:
        return await stock_ota.transfer(args, client, data)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("image")
    parser.add_argument("output", type=Path)
    parser.add_argument("--nor", type=Path)
    parser.add_argument("--rom", type=Path)
    parser.add_argument("--cut", type=int)
    parser.add_argument("--damage", type=lambda n: int(n, 0), help="flip the byte at this offset on the way")
    parser.add_argument("--then", type=Path, help="after --damage, send this package to the update screen and install it")
    parser.add_argument("--update-screen", action="store_true", help="start in stock's QR code screen; needs a settled flash")
    parser.add_argument("--refused", default=r"Booting Zephyr(?s:.*)ota_type", help="UART pattern of the restart after --damage")
    parser.add_argument("--ready", default="view 16 focused", help="UART pattern that says the watch is up")
    args = parser.parse_args()
    args.pair = args.image == "pair"
    out = args.output.resolve()
    if not args.pair:
        data = Path(args.image).read_bytes()
        app, _, _ = image.verify_package(data, PROFILE.model)
    out.mkdir(parents=True)
    CutOta.limit = args.cut
    env = dict(os.environ, EXPLORATORY="1")
    if args.nor:
        env.update(NOR=str(args.nor.resolve()), ROM=str(args.rom.resolve()))
    started = []
    captured = out / "nor.bin"

    def start(name, *argv):
        with (out / f"{name}.log").open("wb") as log:
            process = subprocess.Popen(argv, stdout=log, stderr=log, env=env, start_new_session=True)
        started.append(process)
        return process

    def wait_uart(pattern, timeout, since=0):
        end = time.monotonic() + timeout
        path = out / "run/uart0.log"
        while time.monotonic() < end:
            text = path.read_bytes()[since:] if path.is_file() else b""
            if re.search(pattern, text):
                return
            if emulator.poll() is not None:
                raise SystemExit(f"The emulator exited, see {out / 'emulator.log'}")
            time.sleep(0.1)
        raise SystemExit(f"Timed out waiting for {pattern!r}")

    try:
        start("controller", sys.executable, str(ROOT / "radio/controller.py"), str(HCI))
        time.sleep(0.5)
        emulator = start("emulator", str(ROOT / "bin/emu"), "--headless", "--seconds", "3000", "--output",
                         str(out / "run"), "--hci-port", str(HCI), "--qmp-port", str(QMP),
                         *(["--gdb-port", str(GDB)] if args.update_screen else []))
        if args.update_screen:
            args.ready = "view 62 focused"
            force_update_screen()
        wait_uart(args.ready.encode(), 60)
        time.sleep(3)
        if args.pair:
            asyncio.run(pair())
            save_nor(captured, out / "run/nor.bin")
            print("paired", flush=True)
            return
        failure = []

        def capture():
            try:
                recovery.capture_reset(QMP, captured, PROFILE.model.nor_bytes, 3000)
            except Exception as error:
                failure.append(error)

        watcher = threading.Thread(target=capture, daemon=True)
        failing = args.cut or args.damage
        if not failing:
            watcher.start()
        if args.damage:
            data = bytearray(data)
            data[args.damage] ^= 0xFF
        uart_size = (out / "run/uart0.log").stat().st_size
        try:
            print(asyncio.run(send(bytes(data))), flush=True)
        except Cut:
            pass
        if args.then:
            wait_uart(args.refused.encode(), 60, uart_size)
            time.sleep(6)
            (out / "screen.ppm").write_bytes((out / "run/frame.ppm").read_bytes())
            data = args.then.read_bytes()
            app, _, _ = image.verify_package(data, PROFILE.model)
            watcher.start()
            print(asyncio.run(send(data)), flush=True)
        elif failing:
            time.sleep(5)
            (out / "screen.ppm").write_bytes((out / "run/frame.ppm").read_bytes())
            save_nor(captured, out / "run/nor.bin")
            print(f"pending installs: {len(list(recovery.pending_records(captured.read_bytes())))}")
            return
        watcher.join(60)
        if failure or not captured.is_file():
            raise SystemExit(f"No install reboot: {failure}")
        temp = out / "TEMP.bin"
        temp.write_bytes(image.container(data, PROFILE.model)[0]["TEMP.bin"])
        result = recovery.recover(SimpleNamespace(
            fixtures=ROOT / "local/fixtures-wp3", crown_held=False, charger_connected=False, pending_temp=temp,
            pending_nand=None, qmp_port=None, nor=captured, output=out / "install"), PROFILE)
        installed = PROFILE.model.app.read((out / "install/nor.bin").read_bytes())
        print(result, "app identical:", installed[:len(app)] == app)
        skipping = bytearray((out / "install/nor.bin").read_bytes())
        rom = bytearray((ROOT / "local/runtime/compat.bin").read_bytes())
        PROFILE.model.app.stage(skipping, watch_face_preview(app, rom))
        (out / "install/emulator-only-nor.bin").write_bytes(skipping)
        (out / "install/emulator-only-rom.bin").write_bytes(rom)
    finally:
        for process in started:
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGTERM)


main()
