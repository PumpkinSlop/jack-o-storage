#!/usr/bin/env python3
"""Builds crates/jos-pumpkin/pack/ from Refined Storage 2 (MIT) block/item models and textures.

usage: import_rs2_assets.py <refinedstorage2 checkout>
Rewrites the `refinedstorage` namespace to `jos`, writes Jack O'Storage blockstates, item model
definitions and the RS2 MIT notice. Re-run after updating RS2; output is committed.
"""
import json, os, re, shutil, sys

RS2 = sys.argv[1]
SRC = os.path.join(RS2, "refinedstorage-common/src/main/resources/assets/refinedstorage")
HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "../crates/jos-pumpkin/pack")
A = os.path.join(OUT, "assets/jos")
CABLE_TEX = "jos:block/cable/light_blue"

shutil.rmtree(OUT, ignore_errors=True)
for sub in ("textures/block", "textures/item", "models/block", "models/item"):
    shutil.copytree(os.path.join(SRC, sub), os.path.join(A, sub))

def rewrite(path):
    with open(path) as f:
        text = f.read()
    text = text.replace("refinedstorage:", "jos:")
    with open(path, "w") as f:
        f.write(text)

for root, _, files in os.walk(os.path.join(A, "models")):
    for name in files:
        rewrite(os.path.join(root, name))

def write(rel, value):
    path = os.path.join(A, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        json.dump(value, f, indent=1)

def has_tex(rel):
    return os.path.exists(os.path.join(A, "textures", rel + ".png"))

def cube(name, folder, bottom="block/bottom"):
    t = lambda side: f"jos:block/{folder}/{side}"
    write(f"models/block/jos/{name}.json", {
        "parent": "minecraft:block/cube",
        "textures": {"particle": t("front"), "north": t("front"), "south": t("back"),
                     "east": t("right"), "west": t("left"), "up": t("top"), "down": "jos:" + bottom}})
    return f"jos:block/jos/{name}"

def child(name, parent, textures):
    write(f"models/block/jos/{name}.json", {"parent": parent, "textures": textures})
    return f"jos:block/jos/{name}"

# Model per block. Directional RS2 blocks face north (no facing property in Jack O'Storage v1).
models = {
    "controller": "jos:block/controller/off",
    "disk_drive": "jos:block/disk_drive/base",
    "grid": cube("grid", "grid"),
    "crafting_grid": cube("crafting_grid", "crafting_grid"),
    "disk_interface": cube("disk_interface", "disk_interface"),
    "storage_monitor": cube("storage_monitor", "storage_monitor"),
    "detector": "jos:block/detector/unpowered",
    "interface": child("interface", "minecraft:block/cube_all", {"all": "jos:block/interface/inactive"}),
}
for part in ("constructor", "destructor"):
    models[part] = child(part, "jos:block/constructor_destructor/inactive", {
        "front": f"jos:block/{part}/front", "cutout": f"jos:block/{part}/cutouts/inactive",
        "border": "jos:block/cable/part_border", "cable": CABLE_TEX, "particle": CABLE_TEX})
for size in ("1k", "4k", "16k", "64k"):
    models[f"{size}_storage_block"] = child(f"{size}_storage_block", "minecraft:block/cube_all",
                                            {"all": f"jos:block/storage_block/{size}_storage_block"})
# Cable parts (importer/exporter/external storage) with the cable texture filled in.
for part in ("importer", "exporter", "external_storage"):
    models[part] = child(part, f"jos:block/{part}/base",
                         {"cable": CABLE_TEX, "border": "jos:block/cable/part_border", "particle": CABLE_TEX})

core = child("cable_core", "jos:block/cable/core/base", {"cable": CABLE_TEX, "particle": CABLE_TEX})
ext = child("cable_extension", "jos:block/cable/extension/base", {"cable": CABLE_TEX, "particle": CABLE_TEX})

# Fill any '#ref' a used model leaves unresolved with the cable texture.
def resolve(model_id, seen=None):
    seen = seen or set()
    if not model_id.startswith("jos:") or model_id in seen:
        return set(), set()
    seen.add(model_id)
    path = os.path.join(A, "models", model_id[4:] + ".json")
    if not os.path.exists(path):
        return set(), set()
    d = json.load(open(path))
    refs = set(re.findall(r'"#([a-z_0-9]+)"', json.dumps(d.get("elements", []))))
    defined = set((d.get("textures") or {}).keys())
    if d.get("parent"):
        r2, d2 = resolve(d["parent"], seen)
        refs |= r2; defined |= d2
    return refs, defined

for name, model in list(models.items()) + [("cable_core", core), ("cable_extension", ext)]:
    refs, defined = resolve(model)
    missing = refs - defined
    if missing:
        path = os.path.join(A, "models", model[4:] + ".json")
        d = json.load(open(path)); d.setdefault("textures", {}).update({m: CABLE_TEX for m in missing})
        json.dump(d, open(path, "w"), indent=1)

rot = {"north": {}, "east": {"y": 90}, "south": {"y": 180}, "west": {"y": 270}, "up": {"x": 270}, "down": {"x": 90}}
# Must match jos-pumpkin content: HORIZONTAL blocks get `facing` (front towards the placer),
# ATTACHMENTS get a 6-way `facing` (the side they sit on) and a cable core.
HORIZONTAL = ("disk_drive", "grid", "crafting_grid", "disk_interface", "storage_monitor")
ATTACHMENTS = ("importer", "exporter", "external_storage", "constructor", "destructor")
for name, model in models.items():
    if name in HORIZONTAL:
        variants = {f"facing={d}": {"model": model, **rot[d]} for d in ("north", "south", "east", "west")}
        write(f"blockstates/{name}.json", {"variants": variants})
    elif name in ATTACHMENTS:
        write(f"blockstates/{name}.json", {"multipart": [{"apply": {"model": core}}] + [
            {"when": {"facing": d}, "apply": {"model": model, **r}} for d, r in rot.items()]})
    else:
        write(f"blockstates/{name}.json", {"variants": {"": {"model": model}}})
write("blockstates/cable.json", {"multipart": [{"apply": {"model": core}}] + [
    {"when": {d: "true"}, "apply": {"model": ext, **r}} for d, r in rot.items()]})
models["cable"] = core

# Item model definitions: block items use the block model, others the RS2 item texture.
ITEM_TEX = {"raw_silicon": "silicon"}
items = ["1k_storage_disk", "4k_storage_disk", "16k_storage_disk", "64k_storage_disk",
         "1k_storage_part", "4k_storage_part", "16k_storage_part", "64k_storage_part",
         "basic_processor", "improved_processor", "advanced_processor", "processor_binding",
         "quartz_enriched_iron", "silicon", "raw_silicon", "construction_core", "destruction_core", "wrench"]
for name, model in models.items():
    write(f"items/{name}.json", {"model": {"type": "minecraft:model", "model": model}})
for name in items:
    tex = ITEM_TEX.get(name, name)
    assert has_tex(f"item/{tex}"), tex
    write(f"models/item/jos/{name}.json", {"parent": "minecraft:item/generated",
                                           "textures": {"layer0": f"jos:item/{tex}"}})
    write(f"items/{name}.json", {"model": {"type": "minecraft:model", "model": f"jos:item/jos/{name}"}})

shutil.copy(os.path.join(RS2, "LICENSE.md"), os.path.join(OUT, "LICENSE-RS2.md"))
with open(os.path.join(OUT, "CREDITS.txt"), "w") as f:
    f.write("Jack O'Storage block and item art: models and textures from Refined Storage 2\n"
            "(https://github.com/refinedmods/refinedstorage2), Copyright (c) Refined Mods,\n"
            "MIT License (see LICENSE-RS2.md). Namespace changed to `jos`.\n")
print("blocks", len(models), "items", len(items))
