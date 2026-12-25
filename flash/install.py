"""Puts a loader and apps on the app volume of settled virtual flash (see bin/prepare).

A first boot factory-resets the watch and formats the app volume, so packages go in after it.
Runs in the cmf-watch-utils environment: install.py SETTLED TARGET STOCK_WP2 RUNTIME QEMU GDB LOADER [APP|NAME=FILE...]
NAME=FILE puts a file next to the packages: 0_p00.jpg is the file p00.jpg of the app in slot 0.
"""
import os
import shutil
import struct
import sys
import tempfile
from argparse import Namespace
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from cmf_watch_utils.emu import prepare
from cmf_watch_utils.emu.profiles import PROFILES
from cmf_watch_utils.emu.vm import runtime_env

from flash.volume import add_directory

APP_SLOTS = "0123456789ABCDEFGHIJKNOP"  # SLOT_NAMES in the SDK's wp2-core/src/layout.rs


def app_volume(loader, apps, files):
    if len(apps) > len(APP_SLOTS):
        raise SystemExit(f"At most {len(APP_SLOTS)} apps")
    offset, size = next((row[4], row[5]) for row in prepare.WP3_PARTITIONS if row[0] == "udisk")
    volume = prepare.empty_app_volume(size)
    add_directory(volume, "wp2apps", {"L.pkg": loader} | {f"{s}.pkg": app for s, app in zip(APP_SLOTS, apps)} | files)
    return offset, volume


def main():
    settled, target, stock, runtime, qemu, gdb, loader = map(Path, sys.argv[1:8])
    apps = [Path(argument) for argument in sys.argv[8:] if "=" not in argument]
    files = {name: Path(path).read_bytes() for name, _, path in (a.partition("=") for a in sys.argv[8:]) if path}
    profile = PROFILES["wp3-stock"]
    offset, volume = app_volume(loader.read_bytes(), [app.read_bytes() for app in apps], files)
    target.mkdir(parents=True)
    with tempfile.TemporaryDirectory(dir=target) as folder:
        work = Path(folder)
        header = bytearray(512)
        struct.pack_into("<III", header, 0, offset, len(volume), prepare.STAGING + len(header))
        (work / "resources.bin").write_bytes(header + volume)
        # As in cmf-watch-utils, Watch Pro 2 stock is the NAND writer.
        writer_nor, app = prepare.build_nor(prepare.Image(stock.read_bytes()), PROFILES["wp2-stock"])
        (work / "nor.bin").write_bytes(writer_nor)
        (work / "app.bin").write_bytes(app)
        shutil.copy(settled / "nand-id.bin", work)
        args = Namespace(rom=runtime / "compat.bin", runtime_dir=None)
        pending = work / "nand.pending"
        env = runtime_env(args, profile.model, NOR=work / "nor.bin", NAND=settled / profile.nand_filename,
                          NAND_EXPORT=pending, NAND_PROGRAM=runtime / "provision-nand.bin",
                          NAND_STAGING=work / "resources.bin", LARGE_NAND=1)
        prepare.provision_nand(args, profile, work, env, str(qemu), str(gdb), runtime / "provision-nand.elf", pending)
        os.replace(pending, target / profile.nand_filename)
    for name in ("nor.bin", "nand-id.bin", "wfc-index.txt"):
        shutil.copy(settled / name, target)


if __name__ == "__main__":
    main()
