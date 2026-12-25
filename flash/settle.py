"""Takes fresh virtual flash through its first boot, which factory-resets it, and saves the result: settle.py TARGET.

FIXTURES is the fresh flash. Needs only python3; boots stock through bin/emu.
"""
import os
import shutil
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

from drive.walk import Watch

APP = slice(0x24000, 0x24000 + 0x34B000)  # app partition in NOR


def main():
    target = Path(sys.argv[1]).resolve()
    fresh = Path(os.environ["FIXTURES"])
    target.mkdir(parents=True)
    run = Path(tempfile.mkdtemp(prefix="settle-", dir=ROOT / "local/runs")) / "run"
    # cmf-watch-utils drops QEMU_WP2_* from the environment, so the variable is set next to QEMU.
    qemu = run.parent / "qemu"
    qemu.write_text(f'#!/bin/sh\nQEMU_WP2_STORAGE_SNAPSHOT="{run}/storage" '
                    f'exec "{ROOT}/local/sysroot/usr/bin/qemu-system-arm" "$@"\n')
    qemu.chmod(0o755)
    os.environ["EMU_ARGS"] = f"--qemu '{qemu}'"
    watch = Watch(run)
    try:
        watch.wait("view 16 focused")
        watch.sleep(3)
        watch.send("snapshot 1")
        acknowledged = run / "storage.ack"
        watch.until(acknowledged.is_file, 30, "storage snapshot")
        if acknowledged.read_text().split() != ["1", "ok"]:
            raise SystemExit(f"Snapshot failed, see {run}")
    finally:
        watch.close()
    # bin/emu patches the app to skip setup; the stock one goes back.
    nor = bytearray((run / "storage.nor").read_bytes())
    nor[APP] = (fresh / "nor.bin").read_bytes()[APP]
    (target / "nor.bin").write_bytes(nor)
    shutil.move(run / "storage.nand", target / "nand-defaults.bin")
    for name in ("nand-id.bin", "wfc-index.txt"):
        shutil.copy(fresh / name, target)


if __name__ == "__main__":
    main()
