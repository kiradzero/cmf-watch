"""Joins the snapshots of a walk into sheet.png, oldest first: sheet.py RUN (needs Pillow)."""
import sys
from pathlib import Path

from PIL import Image


def main():
    run = Path(sys.argv[1])
    paths = sorted((p for p in run.glob("*.ppm") if p.name != "frame.ppm"), key=lambda p: p.stat().st_mtime_ns)
    frames = [Image.open(path) for path in paths]
    sheet = Image.new("RGB", (sum(f.width for f in frames), max(f.height for f in frames)))
    x = 0
    for frame in frames:
        sheet.paste(frame, (x, 0))
        x += frame.width
    sheet.thumbnail((1600, 1600))
    sheet.save(run / "sheet.png")
    print(run / "sheet.png", *(p.stem for p in paths))


if __name__ == "__main__":
    main()
