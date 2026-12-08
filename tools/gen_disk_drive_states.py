#!/usr/bin/env python3
"""Generates the occupied Disk Drive assets of the jos pack (run from the repo root).

Block `jos:disk_drive_disks` has `facing` and `disks` (1-8). Its blockstate is a multipart: the RS2
drive body, plus one small disk model per slot that is shown while `disks` > slot index, so the front
shows one disk per inserted disk. Slots fill in order, two columns by four rows (RS2 front layout).
"""
import json
import pathlib

ROOT = pathlib.Path("crates/jos-pumpkin/pack/assets/jos")
FACING_Y = {"north": 0, "south": 180, "east": 90, "west": 270}
# Slot cells: block-space x of the left edge for the texture-left and texture-right column (the north
# face reads right-to-left in x), and the top y in texture pixels for the four rows.
COLS = [9, 2]
ROW_TOPS = [2, 5, 8, 11]
# The RS2 disk model (models/block/disk/disk.json) sits in the top-right cell: x 11-16, y 14-16.
BASE_X, BASE_Y = 11, 14


def disk_elements(slot):
    col, row = slot % 2, slot // 2
    dx = COLS[col] - BASE_X
    dy = -ROW_TOPS[row]
    src = json.loads((ROOT / "models/block/disk/disk.json").read_text())
    out = []
    for e in src["elements"]:
        e = json.loads(json.dumps(e))
        e["from"][0] += dx
        e["to"][0] += dx
        e["from"][1] += dy
        e["to"][1] += dy
        e["name"] = f"Disk {slot} {e['name']}"
        out.append(e)
    return src["textures"], out


def main():
    models = ROOT / "models/block/disk_drive"
    models.mkdir(parents=True, exist_ok=True)
    for slot in range(8):
        tex, elements = disk_elements(slot)
        (models / f"disk_{slot}.json").write_text(
            json.dumps({"textures": tex, "elements": elements}, indent=1) + "\n"
        )
    parts = []
    for facing, y in FACING_Y.items():
        apply = {"model": "jos:block/disk_drive/base"}
        if y:
            apply["y"] = y
        parts.append({"when": {"facing": facing}, "apply": apply})
    for slot in range(8):
        shown = "|".join(str(n) for n in range(slot + 1, 9))
        for facing, y in FACING_Y.items():
            apply = {"model": f"jos:block/disk_drive/disk_{slot}"}
            if y:
                apply["y"] = y
            parts.append(
                {"when": {"AND": [{"facing": facing}, {"disks": shown}]}, "apply": apply}
            )
    (ROOT / "blockstates/disk_drive_disks.json").write_text(
        json.dumps({"multipart": parts}, indent=1) + "\n"
    )


if __name__ == "__main__":
    main()
