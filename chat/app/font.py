#!/usr/bin/env python3
"""Writes a module with one font: font.py FONT SIZE OUTPUT.rs [LETTERS]. Without letters, ASCII and Russian.

chat/app/src/inter.rs      Inter-Regular.ttf 28
chat/app/src/lettera.rs      LetteraMonoLL-Regular.otf 20 " ·ABC...Z0123456789"
chat/app/src/ndot.rs         Ndot57-Regular.otf 72 ACDELU
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

path, size, output, *letters = sys.argv[1:]
font = ImageFont.truetype(path, int(size))
ascent, descent = font.getmetrics()
codes = map(ord, set(letters[0])) if letters else [*range(0x20, 0x7F), 0x401, *range(0x410, 0x450), 0x451]
glyphs, bits = [], bytearray()
for code in sorted(codes):
    char = chr(code)
    left, top, right, bottom = font.getbbox(char)
    w, h = max(right - left, 0), max(bottom - top, 0)
    glyphs.append((code, round(font.getlength(char)), left, top, w, h, len(bits)))
    if w and h:
        image = Image.new("L", (w, h))
        ImageDraw.Draw(image).text((-left, -top), char, font=font, fill=255)
        levels = [round(value / 17) for value in image.tobytes()] + [0]
        bits += bytes(levels[i] << 4 | levels[i + 1] for i in range(0, w * h, 2))

out = [f"// Written by chat/app/font.py from {Path(path).name}, size {size}."]
if Path(path).name.startswith("Inter"):
    out.append("// Copyright (c) 2016 The Inter Project Authors (https://github.com/rsms/inter), SIL Open Font License 1.1.")
out += ["PLACEHOLDER", f"static GLYPHS: [Glyph; {len(glyphs)}] = ["]
out += [f"    {glyph}," for glyph in glyphs]
out += ["];", f"static BITS: [u8; {len(bits)}] = ["]
out += ["    " + ",".join(map(str, bits[i:i + 32])) + "," for i in range(0, len(bits), 32)]
out += ["];", ""]
out[out.index("PLACEHOLDER")] = ("use crate::text::{Font, Glyph};\n\n"
                                 f"pub static FONT: Font = Font {{ height: {ascent + descent}, glyphs: &GLYPHS, bits: &BITS }};")
Path(output).write_text("\n".join(out))
