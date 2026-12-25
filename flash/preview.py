"""Skips first-time setup in a patched app. The result is for the emulator only: never put it on a watch.

Runs in the cmf-watch-utils environment: preview.py APP ROM OUTPUT_DIRECTORY
"""
import sys
from pathlib import Path

from cmf_watch_utils.emu.preview import watch_face_preview


def main():
    app, rom, output = map(Path, sys.argv[1:])
    preview_rom = bytearray(rom.read_bytes())
    preview_app = watch_face_preview(app.read_bytes(), preview_rom)
    (output / "emulator-only-app.bin").write_bytes(preview_app)
    (output / "emulator-only-rom.bin").write_bytes(preview_rom)


if __name__ == "__main__":
    main()
