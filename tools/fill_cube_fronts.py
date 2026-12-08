#!/usr/bin/env python3
"""Make the front faces of full-cube jos machines opaque.

RS2 draws grid/crafting grid/disk interface fronts as a frame plus an emissive
screen overlay. Our models are plain cubes, so the screen hole was transparent:
the block counts as a full occluding cube and you could see through the world.
This composites `<block>/front.png` over `<block>/cutouts/light_blue.png` (the
RS2 default network colour) and fills any leftover transparency with the
darkest frame colour, writing `<block>/front_screen.png`. Models point at it.
"""
from pathlib import Path
from PIL import Image

PACK = Path(__file__).resolve().parents[1] / "crates/jos-pumpkin/pack/assets/jos"
BLOCKS = ["grid", "crafting_grid", "disk_interface"]

for block in BLOCKS:
    tex = PACK / "textures/block" / block
    front = Image.open(tex / "front.png").convert("RGBA")
    screen = Image.open(tex / "cutouts/light_blue.png").convert("RGBA")
    out = Image.alpha_composite(screen, front)
    opaque = [p for p in out.getdata() if p[3] == 255]
    dark = min(opaque, key=lambda p: p[0] + p[1] + p[2]) if opaque else (0, 0, 0, 255)
    out.putdata([p if p[3] == 255 else dark for p in out.getdata()])
    out.save(tex / "front_screen.png")
    model = PACK / "models/block/jos" / f"{block}.json"
    text = model.read_text()
    text = text.replace(f'"jos:block/{block}/front"', f'"jos:block/{block}/front_screen"')
    model.write_text(text)
    holes = sum(1 for p in out.getdata() if p[3] < 255)
    print(block, "holes", holes)
