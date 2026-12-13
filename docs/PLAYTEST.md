# Jack O'Storage play-test

Server: PumpkinSlop/Pumpkin `master` @ `b3e32320f` (`PLUGIN_API_VERSION` 12).
Plugin: `artifacts/jos_pumpkin.wasm` (sha256 in `artifacts/jos_pumpkin.wasm.sha256`).

## Load

1. Copy `modkit-core.wasm` (PumpkinSlop/modkit `@ 1d5fb13`, not leftover `modkit-energy.wasm`) and `jos_pumpkin.wasm` into the server `plugins/` directory. Host must load `modkit-core` first (`jos` lists it in `dependencies`). If upgrading: `mkdir -p plugins/data/modkit-core && cp -an plugins/data/modkit-energy/. plugins/data/modkit-core/` then remove `modkit-energy.wasm`.
2. Start the fork. Log should show plugin `modkit-core` then `jos` loaded.
3. Optional: Fabric companion `pumpkinslop-client` with `REGISTRY` cap.

## In game

1. `/jos kit` — controller, cable, disk drive, grids, IO, pattern grid, autocrafter, disks, silicon, processor, speed/stack upgrades, blank pattern.
2. Place **controller**.
3. Place **cable** adjacent.
4. Place **disk drive** adjacent to the cable.
5. Place **grid** adjacent to the cable.
6. Right-click the disk drive. Put `jos:1k_storage_disk` in a top slot.
7. Right-click the grid. Insert a stack (dirt). Extract with a click.
8. `/jos pf` — stored PF, capacity 32000. A pumpkin-dynamics Stirling Dynamo adjacent to the Controller should raise stored PF (same `modkit-core` map).
9. Right-click **crafting grid**. Shift-clicking the result slot crafts oak logs from the network into planks when a log is stored.
10. Importer/exporter: attach to a cable facing a chest. Filter GUI (empty block-list = all; paper slot toggles allow/block). Slot 10: redstone Ignore / High / Low (default Ignore). Third-row slots 18–21: speed (sugar recipe, extra ops/tick) and stack (sticky piston recipe, 64 vs 1). Interface does all six sides. Constructor/destructor share that redstone slot. Detector still has no redstone *output*.
11. External storage: facing chest is network storage. Put dirt in the chest → it shows in the grid. Insert from the grid → next tick it appears in the chest. Grid cannot overfill the chest (extra goes to disks). Hopper/player edits in the same tick as a grid move are merged, not overwritten.
12. Constructor places a network block into air on its facing side. Destructor eats that block back into the network.
13. Detector GUI: slot 0 resource, slot 1 compare mode, slot 2 amount. No redstone output (host gap).
14. Storage monitor: right-click with an item to lock it; empty hand extracts a stack (sneak = 1).
15. `/jos search oak && >0` — query the player's network (workaround for no chest search box).
16. Pattern grid: set a 3×3 like the crafting grid, click the encode slot, get a Pattern. Put it in an Autocrafter on the network; it crafts that recipe from stored ingredients.

## Join (textures)

On join, server sends the plugin resource pack (`CAddResourcePack`, not forced, prompt "Jack O'Storage textures"). Accept it.

Server log should show, in order:

1. `jos resource pack built` with `url` and `sha1` (GET `/` on the pack HTTP is 404; the zip is `{url}`).
2. `jos configure hold` then `jos configure Registry sent` with block/item counts.
3. `jos configure complete`.
4. Companion: `jos Hello received`, `jos set-sees-plugin-block-ids(true)`, `jos Welcome sent`, `jos play Registry sent`.
5. `jos sending resource pack` (`reason=join`, and again `reason=hello` for companion).
6. `jos resource pack status` after the client accepts/declines.

`/jos kit` items should use the pack's `assets/jos/items/*.json` + colored 16x16 textures (not purple/black). Names: companion resolves `item.jos.*` from Registry translations (Language mixin; JOIN must not drop the table). Vanilla sees `item_name` / JSON `fallback` (and pack lang if the pack is accepted).

Disk drive GUI: insert logs `jos disk insert`; remove logs `jos disk remove`. Disk contents persist in BE NBT and ride on `jos:disk` item data. Grid insert/extract logs `jos grid insert` / `jos grid extract`. GUI open logs `jos gui open`. Empty-hand click on a listed stack must not panic the store.

Place a controller: log `jos placed`. Break it: block stays gone, drops a named Controller plus any disks, log `jos broke`. After place, companion should show the jos texture immediately (not note_block until resync).

Opening/closing a JOS GUI must not kill the plugin store. After close, `/jos kit` still works.

## Companion

Config-phase: server `hold`s, sends `S2C Registry` (id 5) on `pumpkinslop:s2c`, then `complete`.
Play: client `Hello`, server `Welcome` + `set-sees-plugin-block-ids(true)`. Pack is also sent on `PlayerJoin` so vanilla gets textures without Hello.

Vanilla clients without the companion still get the pack. Placed blocks stay note_block / chorus_plant unless the companion remaps state ids.
